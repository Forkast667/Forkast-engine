//! A protocol-independent view over `LedgerCloseMeta`.

use crate::error::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use stellar_xdr::{
    GeneralizedTransactionSet, Hash, LedgerCloseMeta, LedgerEntryChange, LedgerHeader, Limits,
    MuxedAccount, Preconditions, Transaction, TransactionEnvelope, TransactionExt, TransactionMeta,
    TransactionPhase, TransactionResult, TransactionResultPair, TransactionSetV1,
    TransactionSignaturePayload, TransactionSignaturePayloadTaggedTransaction, TxSetComponent,
    TxSetComponentTxsMaybeDiscountedFee, WriteXdr,
};

/// SHA-256 of the network passphrase.
pub fn network_id(passphrase: &str) -> Hash {
    Hash(Sha256::digest(passphrase.as_bytes()).into())
}

pub struct LedgerView {
    pub sequence: u32,
    pub close_time: u64,
    pub protocol: u32,
    pub base_reserve: u32,
    pub tx_set_hash: Hash,
    /// Transactions in apply order.
    pub txs: Vec<TxView>,
}

pub struct TxView {
    pub hash: Hash,
    /// Absent only for unrelated transactions in trimmed bundle ledgers.
    pub envelope: Option<TransactionEnvelope>,
    pub result: TransactionResult,
    pub fee_changes: Vec<LedgerEntryChange>,
    /// Changes made before the operations (sequence number bump).
    pub changes_before: Vec<LedgerEntryChange>,
    pub operation_changes: Vec<LedgerEntryChange>,
    pub changes_after: Vec<LedgerEntryChange>,
    /// Fee refunds applied after all transactions of the ledger.
    pub post_fee_changes: Vec<LedgerEntryChange>,
}

struct Applied<'a> {
    result: &'a TransactionResultPair,
    fee: &'a [LedgerEntryChange],
    meta: &'a TransactionMeta,
    post_fee: &'a [LedgerEntryChange],
}

impl LedgerView {
    pub fn sequence_of(meta: &LedgerCloseMeta) -> u32 {
        header(meta).ledger_seq
    }

    pub fn new(meta: &LedgerCloseMeta, network_id: &Hash) -> Result<Self> {
        let header = header(meta);
        let (tx_set, applied): (&GeneralizedTransactionSet, Vec<Applied>) = match meta {
            LedgerCloseMeta::V0(_) => {
                return Err(Error::Source(format!(
                    "ledger {} predates Soroban",
                    header.ledger_seq
                )))
            }
            LedgerCloseMeta::V1(v) => (
                &v.tx_set,
                v.tx_processing
                    .iter()
                    .map(|p| Applied {
                        result: &p.result,
                        fee: &p.fee_processing.0,
                        meta: &p.tx_apply_processing,
                        post_fee: &[],
                    })
                    .collect(),
            ),
            LedgerCloseMeta::V2(v) => (
                &v.tx_set,
                v.tx_processing
                    .iter()
                    .map(|p| Applied {
                        result: &p.result,
                        fee: &p.fee_processing.0,
                        meta: &p.tx_apply_processing,
                        post_fee: &p.post_tx_apply_fee_processing.0,
                    })
                    .collect(),
            ),
        };

        // The transaction set is not in apply order, so match envelopes by hash.
        let mut envelopes = BTreeMap::new();
        for envelope in envelopes_of(tx_set) {
            envelopes.insert(transaction_hash(envelope, network_id)?, envelope);
        }

        let txs = applied
            .into_iter()
            .map(|a| {
                let hash = a.result.transaction_hash.clone();
                let (changes_before, operation_changes, changes_after) = split_meta(a.meta);
                TxView {
                    envelope: envelopes.get(&hash).map(|e| (*e).clone()),
                    result: a.result.result.clone(),
                    fee_changes: a.fee.to_vec(),
                    changes_before,
                    operation_changes,
                    changes_after,
                    post_fee_changes: a.post_fee.to_vec(),
                    hash,
                }
            })
            .collect();

        Ok(Self {
            sequence: header.ledger_seq,
            close_time: header.scp_value.close_time.0,
            protocol: header.ledger_version,
            base_reserve: header.base_reserve,
            tx_set_hash: header.scp_value.tx_set_hash.clone(),
            txs,
        })
    }
}

fn header(meta: &LedgerCloseMeta) -> &LedgerHeader {
    match meta {
        LedgerCloseMeta::V0(v) => &v.ledger_header.header,
        LedgerCloseMeta::V1(v) => &v.ledger_header.header,
        LedgerCloseMeta::V2(v) => &v.ledger_header.header,
    }
}

type Split = (
    Vec<LedgerEntryChange>,
    Vec<LedgerEntryChange>,
    Vec<LedgerEntryChange>,
);

fn split_meta(meta: &TransactionMeta) -> Split {
    match meta {
        TransactionMeta::V3(m) => (
            m.tx_changes_before.0.to_vec(),
            m.operations
                .iter()
                .flat_map(|o| o.changes.0.iter().cloned())
                .collect(),
            m.tx_changes_after.0.to_vec(),
        ),
        TransactionMeta::V4(m) => (
            m.tx_changes_before.0.to_vec(),
            m.operations
                .iter()
                .flat_map(|o| o.changes.0.iter().cloned())
                .collect(),
            m.tx_changes_after.0.to_vec(),
        ),
        _ => (Vec::new(), Vec::new(), Vec::new()),
    }
}

/// Every envelope in a transaction set, in set order.
pub fn envelopes_of(tx_set: &GeneralizedTransactionSet) -> Vec<&TransactionEnvelope> {
    let GeneralizedTransactionSet::V1(set) = tx_set;
    let mut out = Vec::new();
    for phase in set.phases.iter() {
        match phase {
            TransactionPhase::V0(components) => {
                for component in components.iter() {
                    let TxSetComponent::TxsetCompTxsMaybeDiscountedFee(c) = component;
                    out.extend(c.txs.iter());
                }
            }
            TransactionPhase::V1(parallel) => {
                for stage in parallel.execution_stages.iter() {
                    for cluster in stage.0.iter() {
                        out.extend(cluster.0.iter());
                    }
                }
            }
        }
    }
    out
}

pub fn transaction_hash(envelope: &TransactionEnvelope, network_id: &Hash) -> Result<Hash> {
    let tagged_transaction = match envelope {
        TransactionEnvelope::Tx(e) => {
            TransactionSignaturePayloadTaggedTransaction::Tx(e.tx.clone())
        }
        TransactionEnvelope::TxFeeBump(e) => {
            TransactionSignaturePayloadTaggedTransaction::TxFeeBump(e.tx.clone())
        }
        TransactionEnvelope::TxV0(e) => {
            TransactionSignaturePayloadTaggedTransaction::Tx(Transaction {
                source_account: MuxedAccount::Ed25519(e.tx.source_account_ed25519.clone()),
                fee: e.tx.fee,
                seq_num: e.tx.seq_num.clone(),
                cond: match &e.tx.time_bounds {
                    Some(bounds) => Preconditions::Time(bounds.clone()),
                    None => Preconditions::None,
                },
                memo: e.tx.memo.clone(),
                operations: e.tx.operations.clone(),
                ext: TransactionExt::V0,
            })
        }
    };
    let payload = TransactionSignaturePayload {
        network_id: network_id.clone(),
        tagged_transaction,
    };
    Ok(Hash(Sha256::digest(payload.to_xdr(Limits::none())?).into()))
}

/// Per-transaction PRNG seed as stellar-core derives it: SHA-256 of the
/// transaction set hash followed by the apply index.
pub fn prng_seed(tx_set_hash: &Hash, apply_index: u64) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(tx_set_hash.0);
    hasher.update(apply_index.to_be_bytes());
    hasher.finalize().into()
}

/// Strips a ledger down to what a replay bundle needs. Transactions keep their
/// apply position, because the PRNG seed depends on it. Envelopes are kept for
/// `selected` transactions and change lists for `selected` and `touched` ones.
pub fn trim(
    meta: &LedgerCloseMeta,
    selected: &BTreeSet<usize>,
    touched: &BTreeSet<usize>,
    network_id: &Hash,
) -> Result<LedgerCloseMeta> {
    let view = LedgerView::new(meta, network_id)?;
    let envelopes: Vec<TransactionEnvelope> = view
        .txs
        .iter()
        .enumerate()
        .filter(|(i, _)| selected.contains(i))
        .filter_map(|(_, tx)| tx.envelope.clone())
        .collect();
    let keep = |i: usize| selected.contains(&i) || touched.contains(&i);
    let trimmed_set = |old: &GeneralizedTransactionSet| -> Result<GeneralizedTransactionSet> {
        let GeneralizedTransactionSet::V1(old) = old;
        let component =
            TxSetComponent::TxsetCompTxsMaybeDiscountedFee(TxSetComponentTxsMaybeDiscountedFee {
                base_fee: None,
                txs: envelopes.clone().try_into()?,
            });
        Ok(GeneralizedTransactionSet::V1(TransactionSetV1 {
            previous_ledger_hash: old.previous_ledger_hash.clone(),
            phases: vec![TransactionPhase::V0(vec![component].try_into()?)].try_into()?,
        }))
    };

    let mut out = meta.clone();
    match &mut out {
        LedgerCloseMeta::V0(_) => {}
        LedgerCloseMeta::V1(v) => {
            v.tx_set = trimmed_set(&v.tx_set)?;
            let mut processing = v.tx_processing.to_vec();
            for (i, p) in processing.iter_mut().enumerate() {
                if !keep(i) {
                    p.fee_processing = Default::default();
                    p.tx_apply_processing = TransactionMeta::V0(Default::default());
                }
            }
            v.tx_processing = processing.try_into()?;
            v.upgrades_processing = Default::default();
            v.scp_info = Default::default();
            v.evicted_keys = Default::default();
        }
        LedgerCloseMeta::V2(v) => {
            v.tx_set = trimmed_set(&v.tx_set)?;
            let mut processing = v.tx_processing.to_vec();
            for (i, p) in processing.iter_mut().enumerate() {
                if !keep(i) {
                    p.fee_processing = Default::default();
                    p.tx_apply_processing = TransactionMeta::V0(Default::default());
                    p.post_tx_apply_fee_processing = Default::default();
                }
            }
            v.tx_processing = processing.try_into()?;
            v.upgrades_processing = Default::default();
            v.scp_info = Default::default();
            v.evicted_keys = Default::default();
        }
    }
    Ok(out)
}
