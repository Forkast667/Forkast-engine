//! Orchestrates a replay: select transactions, rebuild their pre-state, run the
//! control and target hosts, and assemble the report.

use crate::diff::{compare, summarize, Call};
use crate::error::{Error, Result};
use crate::exec::{self, Declared, Execution, InputEntry, Invocation, SUPPORTED_PROTOCOLS};
use crate::history::{network_id, prng_seed, trim, LedgerView, TxView};
use crate::report::{LedgerSpan, Report, Target, Unreliable, REPORT_FORMAT};
use crate::settings::{NetworkSettings, SettingsOverride};
use crate::source::{Bundle, BundleEntry, HistorySource, StoredEntry, BUNDLE_FORMAT};
use crate::state::{has_ttl, key_of, ttl_key, Origin, Timeline};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Range, RangeInclusive};
use stellar_xdr::{
    ContractEvent, ContractId, FeeBumpTransactionInnerTx, Hash, HostFunction,
    InnerTransactionResultResult, InvokeHostFunctionOp, InvokeHostFunctionResult,
    InvokeHostFunctionSuccessPreImage, LedgerCloseMeta, LedgerEntry, LedgerEntryChange,
    LedgerEntryData, LedgerKey, Limits, MuxedAccount, OperationBody, OperationResult,
    OperationResultTr, ReadXdr, ScAddress, ScVal, SorobanTransactionData,
    SorobanTransactionDataExt, Transaction, TransactionEnvelope, TransactionExt,
    TransactionResultResult, WriteXdr,
};

pub const DEFAULT_MAX_TXS: usize = 5000;

/// Ledgers of requested transactions closer together than this are scanned as one
/// range, so writes between them are seen when rebuilding pre-state.
const MERGE_GAP: u32 = 100;

/// What to replay and what to compare it against.
#[derive(Clone, Debug)]
pub struct ReplayPlan {
    /// Keep transactions whose footprint touches one of these contracts.
    pub contracts: Vec<ContractId>,
    /// Ledger range to scan. Optional when `tx_hashes` is set.
    pub ledgers: Option<RangeInclusive<u32>>,
    /// Replay only these transactions.
    pub tx_hashes: Vec<Hash>,
    /// Protocol of the target run. Defaults to the newest linked host.
    pub target_protocol: Option<u32>,
    /// Network settings changes applied to the target run only.
    pub settings_override: SettingsOverride,
    pub max_txs: usize,
}

impl Default for ReplayPlan {
    fn default() -> Self {
        Self {
            contracts: Vec::new(),
            ledgers: None,
            tx_hashes: Vec::new(),
            target_protocol: None,
            settings_override: SettingsOverride::default(),
            max_txs: DEFAULT_MAX_TXS,
        }
    }
}

/// Progress notifications for user interfaces.
#[derive(Clone, Copy, Debug)]
pub enum Progress {
    Scanned { done: u32, total: u32 },
    Replayed { done: usize, total: usize },
}

/// Replays the plan against a history source.
pub fn replay(plan: &ReplayPlan, source: &dyn HistorySource) -> Result<Report> {
    Ok(run(plan, source, &mut |_| {}, false)?.0)
}

/// [`replay`] with progress notifications.
pub fn replay_with(
    plan: &ReplayPlan,
    source: &dyn HistorySource,
    progress: &mut dyn FnMut(Progress),
) -> Result<Report> {
    Ok(run(plan, source, progress, false)?.0)
}

/// [`replay_with`], also returning a bundle that reproduces the run offline.
pub fn replay_recording(
    plan: &ReplayPlan,
    source: &dyn HistorySource,
    progress: &mut dyn FnMut(Progress),
) -> Result<(Report, Bundle)> {
    let (report, bundle) = run(plan, source, progress, true)?;
    let bundle = bundle.ok_or_else(|| Error::Source("no bundle was recorded".into()))?;
    Ok((report, bundle))
}

/// A Soroban transaction picked for replay.
struct Selected {
    segment: usize,
    sequence: u32,
    close_time: u64,
    protocol: u32,
    base_reserve: u32,
    tx_set_hash: Hash,
    apply_index: usize,
    hash: Hash,
    envelope_size: u32,
    parts: Soroban,
    on_chain: Option<Hash>,
    operation_changes: Vec<LedgerEntryChange>,
    span: Range<u64>,
}

struct Soroban {
    source_account: MuxedAccount,
    op: InvokeHostFunctionOp,
    data: SorobanTransactionData,
}

impl Soroban {
    fn footprint(&self) -> impl Iterator<Item = &LedgerKey> {
        let footprint = &self.data.resources.footprint;
        footprint
            .read_only
            .iter()
            .chain(footprint.read_write.iter())
    }

    fn contract(&self) -> Option<String> {
        match &self.op.host_function {
            HostFunction::InvokeContract(args) => Some(args.contract_address.to_string()),
            _ => None,
        }
    }

    fn function(&self) -> String {
        match &self.op.host_function {
            HostFunction::InvokeContract(args) => args.function_name.to_utf8_string_lossy(),
            HostFunction::UploadContractWasm(_) => "(upload wasm)".into(),
            _ => "(create contract)".into(),
        }
    }

    /// Whether the call invokes, or its footprint uses data of, a wanted contract.
    fn touches(&self, contracts: &[ContractId]) -> bool {
        if contracts.is_empty() {
            return true;
        }
        let wanted = |address: &ScAddress| matches!(address, ScAddress::Contract(id) if contracts.contains(id));
        let invoked = matches!(
            &self.op.host_function,
            HostFunction::InvokeContract(args) if wanted(&args.contract_address)
        );
        invoked
            || self
                .footprint()
                .any(|key| matches!(key, LedgerKey::ContractData(d) if wanted(&d.contract)))
    }
}

fn soroban_parts(envelope: &TransactionEnvelope) -> Option<Soroban> {
    let tx: &Transaction = match envelope {
        TransactionEnvelope::Tx(e) => &e.tx,
        TransactionEnvelope::TxFeeBump(e) => {
            let FeeBumpTransactionInnerTx::Tx(inner) = &e.tx.inner_tx;
            &inner.tx
        }
        TransactionEnvelope::TxV0(_) => return None,
    };
    let TransactionExt::V1(data) = &tx.ext else {
        return None;
    };
    let operation = tx.operations.first()?;
    let OperationBody::InvokeHostFunction(op) = &operation.body else {
        return None;
    };
    Some(Soroban {
        source_account: operation
            .source_account
            .clone()
            .unwrap_or_else(|| tx.source_account.clone()),
        op: op.clone(),
        data: data.clone(),
    })
}

/// The success hash the network recorded, or `None` if the transaction failed.
fn on_chain_success(tx: &TxView) -> Option<Hash> {
    let operations = match &tx.result.result {
        TransactionResultResult::TxSuccess(ops) => ops,
        TransactionResultResult::TxFeeBumpInnerSuccess(pair) => match &pair.result.result {
            InnerTransactionResultResult::TxSuccess(ops) => ops,
            _ => return None,
        },
        _ => return None,
    };
    match operations.first()? {
        OperationResult::OpInner(OperationResultTr::InvokeHostFunction(
            InvokeHostFunctionResult::Success(hash),
        )) => Some(hash.clone()),
        _ => None,
    }
}

/// Contiguous ledger ranges to scan.
fn segments(plan: &ReplayPlan, source: &dyn HistorySource) -> Result<Vec<(u32, u32)>> {
    if plan.contracts.is_empty() && plan.tx_hashes.is_empty() {
        return Err(Error::Plan(
            "give at least one contract or one transaction hash".into(),
        ));
    }
    if let Some(range) = &plan.ledgers {
        if range.is_empty() || *range.start() == 0 {
            return Err(Error::Plan("the ledger range is empty".into()));
        }
        return Ok(vec![(*range.start(), *range.end())]);
    }
    if plan.tx_hashes.is_empty() {
        return Err(Error::Plan("give a ledger range".into()));
    }
    let mut ledgers = BTreeSet::new();
    for hash in &plan.tx_hashes {
        let ledger = source.ledger_of_transaction(hash)?.ok_or_else(|| {
            Error::Plan(format!(
                "transaction {hash} was not found in the source's history"
            ))
        })?;
        ledgers.insert(ledger);
    }
    Ok(merge(ledgers))
}

fn merge(ledgers: BTreeSet<u32>) -> Vec<(u32, u32)> {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for ledger in ledgers {
        match ranges.last_mut() {
            Some(last) if ledger - last.1 <= MERGE_GAP => last.1 = ledger,
            _ => ranges.push((ledger, ledger)),
        }
    }
    ranges
}

/// Records fee changes of all transactions first, then each transaction's own
/// changes, then refunds: the order stellar-core applies them in.
fn record_ledger(timeline: &mut Timeline, view: &LedgerView) -> (Vec<Range<u64>>, BTreeSet<usize>) {
    let mut touched = BTreeSet::new();
    let mut spans = Vec::with_capacity(view.txs.len());
    for (i, tx) in view.txs.iter().enumerate() {
        if timeline.record(&tx.fee_changes).1 {
            touched.insert(i);
        }
    }
    for (i, tx) in view.txs.iter().enumerate() {
        let before = timeline.record(&tx.changes_before).1;
        let (span, during) = timeline.record(&tx.operation_changes);
        let after = timeline.record(&tx.changes_after).1;
        if before || during || after {
            touched.insert(i);
        }
        spans.push(span);
    }
    for (i, tx) in view.txs.iter().enumerate() {
        if timeline.record(&tx.post_fee_changes).1 {
            touched.insert(i);
        }
    }
    (spans, touched)
}

fn run(
    plan: &ReplayPlan,
    source: &dyn HistorySource,
    progress: &mut dyn FnMut(Progress),
    record: bool,
) -> Result<(Report, Option<Bundle>)> {
    let target_protocol = plan
        .target_protocol
        .unwrap_or(SUPPORTED_PROTOCOLS[SUPPORTED_PROTOCOLS.len() - 1]);
    let host_version = exec::host_version(target_protocol).ok_or_else(|| {
        Error::Plan(format!(
            "no host linked for protocol {target_protocol}; supported: {SUPPORTED_PROTOCOLS:?}"
        ))
    })?;
    let segments = segments(plan, source)?;
    let passphrase = source.network_passphrase()?;
    let network = network_id(&passphrase);

    // First pass: pick transactions.
    let total: u32 = segments.iter().map(|(a, b)| b - a + 1).sum();
    let mut selected: Vec<Selected> = Vec::new();
    let mut truncated = false;
    let mut done = 0;
    for (segment, (from, to)) in segments.iter().enumerate() {
        source.ledgers(*from, *to, &mut |meta| {
            let view = LedgerView::new(&meta, &network)?;
            done += 1;
            progress(Progress::Scanned { done, total });
            for (apply_index, tx) in view.txs.iter().enumerate() {
                if !plan.tx_hashes.is_empty() && !plan.tx_hashes.contains(&tx.hash) {
                    continue;
                }
                let Some(envelope) = &tx.envelope else {
                    continue;
                };
                let Some(parts) = soroban_parts(envelope) else {
                    continue;
                };
                if !parts.touches(&plan.contracts) {
                    continue;
                }
                if selected.len() >= plan.max_txs {
                    truncated = true;
                    break;
                }
                selected.push(Selected {
                    segment,
                    sequence: view.sequence,
                    close_time: view.close_time,
                    protocol: view.protocol,
                    base_reserve: view.base_reserve,
                    tx_set_hash: view.tx_set_hash.clone(),
                    apply_index,
                    hash: tx.hash.clone(),
                    envelope_size: envelope.to_xdr(Limits::none())?.len() as u32,
                    parts,
                    on_chain: on_chain_success(tx),
                    operation_changes: tx.operation_changes.clone(),
                    span: 0..0,
                });
            }
            Ok(())
        })?;
    }

    let mut keys = BTreeSet::new();
    let mut wanted = BTreeSet::new();
    for tx in &selected {
        for key in tx.parts.footprint() {
            keys.insert(key.clone());
            wanted.insert(key.clone());
            if has_ttl(key) {
                wanted.insert(ttl_key(key)?);
            }
        }
    }

    // Second pass: record every write to those keys, in apply order.
    let mut timelines = Vec::with_capacity(segments.len());
    let mut recorded: Vec<LedgerCloseMeta> = Vec::new();
    for (segment, (from, to)) in segments.iter().enumerate() {
        let mut timeline = Timeline::new(wanted.clone());
        if !selected.is_empty() {
            source.ledgers(*from, *to, &mut |meta| {
                let view = LedgerView::new(&meta, &network)?;
                let (spans, touched) = record_ledger(&mut timeline, &view);
                let mut picked = BTreeSet::new();
                for tx in selected
                    .iter_mut()
                    .filter(|t| t.segment == segment && t.sequence == view.sequence)
                {
                    tx.span = spans[tx.apply_index].clone();
                    picked.insert(tx.apply_index);
                }
                if record && !(picked.is_empty() && touched.is_empty()) {
                    recorded.push(trim(&meta, &picked, &touched, &network)?);
                }
                Ok(())
            })?;
        }
        timelines.push(timeline);
    }

    let settings = NetworkSettings::load(source)?;
    let target_settings = settings.with_override(&plan.settings_override)?;
    let keys: Vec<LedgerKey> = keys.into_iter().collect();
    let current: BTreeMap<LedgerKey, StoredEntry> = source
        .current_entries(&keys)?
        .into_iter()
        .map(|s| (key_of(&s.entry), s))
        .collect();

    let mut calls = Vec::new();
    let mut unreliable = Vec::new();
    for (index, tx) in selected.iter().enumerate() {
        let (invocation, approximated) =
            prepare(tx, &timelines[tx.segment], &current, &settings, &network)?;
        let outcome = check_control(tx, &settings, &invocation).and_then(|control| {
            let target = exec::execute(target_protocol, &target_settings, &invocation)
                .map_err(|e| format!("target run: {e}"))?;
            Ok((control, target))
        });
        match outcome {
            Ok((mut control, mut target)) => {
                let ignored_checks = ignore_disproved(tx, &mut control, &mut target);
                let call = Call {
                    tx_hash: tx.hash.to_string(),
                    ledger: tx.sequence,
                    protocol: tx.protocol,
                    contract: tx.parts.contract(),
                    function: tx.parts.function(),
                    approximated,
                    ignored_checks,
                };
                calls.push(compare(call, &control, &target));
            }
            Err(reason) => unreliable.push(Unreliable {
                tx_hash: tx.hash.to_string(),
                ledger: tx.sequence,
                function: tx.parts.function(),
                reason,
                approximated,
            }),
        }
        progress(Progress::Replayed {
            done: index + 1,
            total: selected.len(),
        });
    }

    let bundle = record
        .then(|| bundle(&passphrase, &recorded, &current, source))
        .transpose()?;
    let settings_label = (!plan.settings_override.is_empty()).then(|| {
        let label = plan.settings_override.label.clone();
        label.unwrap_or_else(|| "custom settings".into())
    });
    let report = Report {
        format: REPORT_FORMAT.into(),
        network_passphrase: passphrase,
        target: Target {
            protocol: target_protocol,
            host_version: host_version.into(),
            settings_label,
        },
        ledgers: LedgerSpan {
            from: segments.first().map_or(0, |s| s.0),
            to: segments.last().map_or(0, |s| s.1),
        },
        contracts: plan.contracts.iter().map(ToString::to_string).collect(),
        summary: summarize(selected.len(), unreliable.len(), truncated, &calls),
        calls,
        unreliable,
    };
    Ok((report, bundle))
}

/// Assembles the host inputs from the reconstructed pre-state.
fn prepare(
    tx: &Selected,
    timeline: &Timeline,
    current: &BTreeMap<LedgerKey, StoredEntry>,
    settings: &NetworkSettings,
    network: &Hash,
) -> Result<(Invocation, Vec<String>)> {
    let resources = &tx.parts.data.resources;
    let restored: Vec<u32> = match &tx.parts.data.ext {
        SorobanTransactionDataExt::V0 => Vec::new(),
        SorobanTransactionDataExt::V1(ext) => ext.archived_soroban_entries.to_vec(),
    };
    let read_only = resources.footprint.read_only.len();
    let archival = settings.archival()?;
    let live_for = |ledgers: u32| tx.sequence.saturating_add(ledgers.saturating_sub(1));
    let restored_until = live_for(archival.min_persistent_ttl);

    let mut entries = Vec::new();
    let mut approximated = Vec::new();
    let mut classic = 0u32;
    for (position, key) in tx.parts.footprint().enumerate() {
        let stored = current.get(key);
        let (mut entry, origin) =
            timeline.value_before(key, &tx.span, stored.map(|s| &s.entry), tx.sequence);
        if origin == Origin::Approximate {
            approximated.push(serde_json::to_string(key)?);
        }
        let mut live_until = None;
        if has_ttl(key) {
            let is_restored =
                position >= read_only && restored.contains(&((position - read_only) as u32));
            live_until = if is_restored {
                Some(restored_until)
            } else {
                let known = timeline.live_until_before(&ttl_key(key)?, &tx.span, stored);
                if known.is_none() && entry.is_some() {
                    approximated.push(format!("TTL of {}", serde_json::to_string(key)?));
                }
                // An extension by this transaction would be in its metadata, so
                // guess the longest TTL: the replay must not invent rent for one.
                known.or(Some(live_for(archival.max_entry_ttl)))
            };
            // An expired entry is invisible to the contract.
            if live_until.is_some_and(|l| l < tx.sequence) {
                entry = None;
            }
        } else {
            classic += 1;
        }
        if entry.is_none() {
            live_until = None;
        }
        entries.push(InputEntry {
            entry: entry.map(|e| e.to_xdr(Limits::none())).transpose()?,
            live_until,
        });
    }

    let account = tx.parts.source_account.clone().account_id();
    let invocation = Invocation {
        host_function: tx.parts.op.host_function.to_xdr(Limits::none())?,
        resources: resources.to_xdr(Limits::none())?,
        disk_read_entries: classic + restored.len() as u32,
        write_entries: resources.footprint.read_write.len() as u32,
        footprint_entries: entries.len() as u32,
        restored_rw_indices: restored,
        source_account: account.to_xdr(Limits::none())?,
        auth: tx
            .parts
            .op
            .auth
            .iter()
            .map(|a| a.to_xdr(Limits::none()))
            .collect::<std::result::Result<_, _>>()?,
        entries,
        sequence: tx.sequence,
        close_time: tx.close_time,
        network_id: network.0,
        base_reserve: tx.base_reserve,
        prng_seed: prng_seed(&tx.tx_set_hash, tx.apply_index as u64),
        tx_size: tx.envelope_size,
        declared: Declared {
            instructions: resources.instructions,
            disk_read_bytes: resources.disk_read_bytes,
            write_bytes: resources.write_bytes,
            resource_fee: tx.parts.data.resource_fee,
        },
    };
    Ok((invocation, approximated))
}

/// Runs the protocol the transaction really ran under and requires it to
/// reproduce what the network recorded. The error is the reason it did not.
fn check_control(
    tx: &Selected,
    settings: &NetworkSettings,
    invocation: &Invocation,
) -> std::result::Result<Execution, String> {
    if !SUPPORTED_PROTOCOLS.contains(&tx.protocol) {
        return Err(format!(
            "ledger ran protocol {}, and no host is linked for it",
            tx.protocol
        ));
    }
    let control = exec::execute(tx.protocol, settings, invocation)
        .map_err(|e| format!("control run: {e}"))?;
    match &tx.on_chain {
        None if !control.success() => Ok(control),
        None => Err("failed on chain but succeeded in the control run".into()),
        Some(_) if !control.host_success => Err(format!(
            "succeeded on chain but failed in the control run: {}",
            control.error().unwrap_or_default()
        )),
        Some(expected) => {
            let reproduced = success_hash(&control).map_err(|e| format!("control run: {e}"))?;
            if reproduced != *expected {
                return Err("return value or events differ from the on-chain result".into());
            }
            if !writes_match(&tx.operation_changes, &control) {
                return Err("contract data writes differ from the ledger metadata".into());
            }
            Ok(control)
        }
    }
}

/// A network rule the control run breaks, for a transaction the network accepted,
/// shows that today's settings or a guessed TTL differ from what applied then.
/// Such a rule says nothing about the target, so it is dropped from both runs.
fn ignore_disproved(tx: &Selected, control: &mut Execution, target: &mut Execution) -> Vec<String> {
    if tx.on_chain.is_none() {
        return Vec::new();
    }
    let rules: BTreeSet<&str> = control.violations.iter().map(|v| v.rule).collect();
    control.violations.retain(|v| !rules.contains(v.rule));
    target.violations.retain(|v| !rules.contains(v.rule));
    rules.into_iter().map(str::to_string).collect()
}

/// The hash stellar-core stores in a successful result.
fn success_hash(run: &Execution) -> std::result::Result<Hash, stellar_xdr::Error> {
    let events = run
        .events
        .iter()
        .map(|e| ContractEvent::from_xdr(e, Limits::none()))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let return_value = match &run.return_value {
        Some(bytes) => ScVal::from_xdr(bytes, Limits::none())?,
        None => ScVal::Void,
    };
    let preimage = InvokeHostFunctionSuccessPreImage {
        return_value,
        events: events.try_into()?,
    };
    Ok(Hash(
        Sha256::digest(preimage.to_xdr(Limits::none())?).into(),
    ))
}

fn writes_match(changes: &[LedgerEntryChange], control: &Execution) -> bool {
    changes.iter().all(|change| {
        let (LedgerEntryChange::Created(entry) | LedgerEntryChange::Updated(entry)) = change else {
            return true;
        };
        if !matches!(entry.data, LedgerEntryData::ContractData(_)) {
            return true;
        }
        let Ok(key) = key_of(entry).to_xdr(Limits::none()) else {
            return false;
        };
        match control.writes.get(&key) {
            Some(Some(bytes)) => LedgerEntry::from_xdr(bytes, Limits::none())
                .is_ok_and(|written| written.data == entry.data),
            _ => false,
        }
    })
}

fn bundle(
    passphrase: &str,
    ledgers: &[LedgerCloseMeta],
    current: &BTreeMap<LedgerKey, StoredEntry>,
    source: &dyn HistorySource,
) -> Result<Bundle> {
    let mut stored = source.current_entries(&NetworkSettings::keys())?;
    stored.extend(current.values().cloned());
    Ok(Bundle {
        format: BUNDLE_FORMAT.into(),
        network_passphrase: passphrase.into(),
        ledgers: ledgers
            .iter()
            .map(|m| m.to_xdr_base64(Limits::none()))
            .collect::<std::result::Result<_, _>>()?,
        entries: stored
            .into_iter()
            .map(|s| {
                Ok(BundleEntry {
                    xdr: s.entry.to_xdr_base64(Limits::none())?,
                    live_until: s.live_until,
                })
            })
            .collect::<Result<_>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearby_transaction_ledgers_share_one_range() {
        let ledgers = BTreeSet::from([10, 50, 150, 400, 401]);
        assert_eq!(merge(ledgers), vec![(10, 150), (400, 401)]);
    }
}
