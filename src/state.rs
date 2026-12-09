//! Rebuilds the ledger entries a transaction saw before it ran.

use crate::source::StoredEntry;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use stellar_xdr::{
    Hash, LedgerEntry, LedgerEntryChange, LedgerEntryData, LedgerKey, LedgerKeyAccount,
    LedgerKeyClaimableBalance, LedgerKeyConfigSetting, LedgerKeyContractCode,
    LedgerKeyContractData, LedgerKeyData, LedgerKeyLiquidityPool, LedgerKeyOffer,
    LedgerKeyTrustLine, LedgerKeyTtl, Limits, WriteXdr,
};

/// The key a ledger entry is stored under.
pub fn key_of(entry: &LedgerEntry) -> LedgerKey {
    match &entry.data {
        LedgerEntryData::Account(a) => LedgerKey::Account(LedgerKeyAccount {
            account_id: a.account_id.clone(),
        }),
        LedgerEntryData::Trustline(t) => LedgerKey::Trustline(LedgerKeyTrustLine {
            account_id: t.account_id.clone(),
            asset: t.asset.clone(),
        }),
        LedgerEntryData::Offer(o) => LedgerKey::Offer(LedgerKeyOffer {
            seller_id: o.seller_id.clone(),
            offer_id: o.offer_id,
        }),
        LedgerEntryData::Data(d) => LedgerKey::Data(LedgerKeyData {
            account_id: d.account_id.clone(),
            data_name: d.data_name.clone(),
        }),
        LedgerEntryData::ClaimableBalance(c) => {
            LedgerKey::ClaimableBalance(LedgerKeyClaimableBalance {
                balance_id: c.balance_id.clone(),
            })
        }
        LedgerEntryData::LiquidityPool(p) => LedgerKey::LiquidityPool(LedgerKeyLiquidityPool {
            liquidity_pool_id: p.liquidity_pool_id.clone(),
        }),
        LedgerEntryData::ContractData(d) => LedgerKey::ContractData(LedgerKeyContractData {
            contract: d.contract.clone(),
            key: d.key.clone(),
            durability: d.durability,
        }),
        LedgerEntryData::ContractCode(c) => LedgerKey::ContractCode(LedgerKeyContractCode {
            hash: c.hash.clone(),
        }),
        LedgerEntryData::ConfigSetting(c) => LedgerKey::ConfigSetting(LedgerKeyConfigSetting {
            config_setting_id: c.discriminant(),
        }),
        LedgerEntryData::Ttl(t) => LedgerKey::Ttl(LedgerKeyTtl {
            key_hash: t.key_hash.clone(),
        }),
    }
}

/// Soroban entries are the ones that carry a TTL.
pub fn has_ttl(key: &LedgerKey) -> bool {
    matches!(key, LedgerKey::ContractData(_) | LedgerKey::ContractCode(_))
}

/// The key of the TTL entry that belongs to a Soroban entry.
pub fn ttl_key(key: &LedgerKey) -> Result<LedgerKey, stellar_xdr::Error> {
    let hash = Sha256::digest(key.to_xdr(Limits::none())?);
    Ok(LedgerKey::Ttl(LedgerKeyTtl {
        key_hash: Hash(hash.into()),
    }))
}

/// The live-until ledger Stellar RPC reports for an entry in the hot archive.
pub const ARCHIVED: u32 = 0;

struct Write {
    at: u64,
    before: Option<LedgerEntry>,
    after: Option<LedgerEntry>,
}

/// Every write to the keys of interest within the replayed ledgers, in apply order.
#[derive(Default)]
pub struct Timeline {
    wanted: BTreeSet<LedgerKey>,
    writes: BTreeMap<LedgerKey, Vec<Write>>,
    clock: u64,
}

/// How the pre-transaction value of an entry was established.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Recorded in ledger metadata: exact.
    Meta,
    /// Not written since before the transaction's ledger: the current value is the old one.
    Unmodified,
    /// Written after the transaction, so the current value is a guess.
    Approximate,
}

impl Timeline {
    pub fn new(wanted: BTreeSet<LedgerKey>) -> Self {
        Self {
            wanted,
            ..Self::default()
        }
    }

    /// Records one change stream. Returns the positions it occupies and whether
    /// any wanted key appears in it.
    pub fn record(&mut self, changes: &[LedgerEntryChange]) -> (Range<u64>, bool) {
        let start = self.clock;
        let mut touched = false;
        let mut pending: BTreeMap<LedgerKey, LedgerEntry> = BTreeMap::new();
        for change in changes {
            let (key, before, after) = match change {
                LedgerEntryChange::State(entry) => {
                    pending.insert(key_of(entry), entry.clone());
                    continue;
                }
                LedgerEntryChange::Created(entry) => (key_of(entry), None, Some(entry.clone())),
                LedgerEntryChange::Updated(entry) => {
                    let key = key_of(entry);
                    let before = pending.remove(&key);
                    (key, before, Some(entry.clone()))
                }
                LedgerEntryChange::Removed(key) => (key.clone(), pending.remove(key), None),
                LedgerEntryChange::Restored(entry) => {
                    (key_of(entry), Some(entry.clone()), Some(entry.clone()))
                }
            };
            if !self.wanted.contains(&key) {
                continue;
            }
            touched = true;
            self.writes.entry(key).or_default().push(Write {
                at: self.clock,
                before,
                after,
            });
            self.clock += 1;
        }
        self.clock += 1;
        (start..self.clock, touched)
    }

    fn recorded(&self, key: &LedgerKey, span: &Range<u64>) -> Option<Option<&LedgerEntry>> {
        let writes = self.writes.get(key)?;
        if let Some(own) = writes.iter().find(|w| span.contains(&w.at)) {
            return Some(own.before.as_ref());
        }
        if let Some(earlier) = writes.iter().rev().find(|w| w.at < span.start) {
            return Some(earlier.after.as_ref());
        }
        writes
            .iter()
            .find(|w| w.at >= span.end)
            .map(|later| later.before.as_ref())
    }

    /// The value of `key` just before the operations recorded at `span`.
    pub fn value_before(
        &self,
        key: &LedgerKey,
        span: &Range<u64>,
        current: Option<&LedgerEntry>,
        ledger: u32,
    ) -> (Option<LedgerEntry>, Origin) {
        if let Some(value) = self.recorded(key, span) {
            return (value.cloned(), Origin::Meta);
        }
        match current {
            Some(entry) if entry.last_modified_ledger_seq < ledger => {
                (Some(entry.clone()), Origin::Unmodified)
            }
            Some(entry) => (Some(entry.clone()), Origin::Approximate),
            // Never existed, or deleted since: the control check decides.
            None => (None, Origin::Unmodified),
        }
    }

    /// The live-until ledger of a Soroban entry just before `span`.
    pub fn live_until_before(
        &self,
        ttl: &LedgerKey,
        span: &Range<u64>,
        current: Option<&StoredEntry>,
    ) -> Option<u32> {
        match self.recorded(ttl, span).flatten().map(|e| &e.data) {
            Some(LedgerEntryData::Ttl(t)) => Some(t.live_until_ledger_seq),
            // Stellar RPC returns archived entries with `liveUntilLedgerSeq` 0. That
            // says nothing about the TTL the entry had when the transaction ran.
            _ => current
                .and_then(|c| c.live_until)
                .filter(|&l| l != ARCHIVED),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stellar_xdr::{LedgerEntryExt, TtlEntry};

    fn ttl(live_until: u32, modified: u32) -> LedgerEntry {
        LedgerEntry {
            last_modified_ledger_seq: modified,
            data: LedgerEntryData::Ttl(TtlEntry {
                key_hash: Hash([7; 32]),
                live_until_ledger_seq: live_until,
            }),
            ext: LedgerEntryExt::V0,
        }
    }

    fn live_until(entry: &Option<LedgerEntry>) -> u32 {
        match entry.as_ref().map(|e| &e.data) {
            Some(LedgerEntryData::Ttl(t)) => t.live_until_ledger_seq,
            _ => 0,
        }
    }

    #[test]
    fn prefers_own_then_earlier_then_later_then_current() {
        let key = key_of(&ttl(0, 0));
        let mut timeline = Timeline::new(BTreeSet::from([key.clone()]));
        let write = |from, to| {
            vec![
                LedgerEntryChange::State(ttl(from, 1)),
                LedgerEntryChange::Updated(ttl(to, 2)),
            ]
        };
        let (before_first, _) = timeline.record(&[]);
        let (first, touched) = timeline.record(&write(10, 20));
        assert!(touched);
        let (between, _) = timeline.record(&[]);
        let (second, _) = timeline.record(&write(20, 30));
        let (after_all, _) = timeline.record(&[]);

        let at = |span| timeline.value_before(&key, span, None, 5).0;
        assert_eq!(live_until(&at(&first)), 10);
        assert_eq!(live_until(&at(&second)), 20);
        assert_eq!(live_until(&at(&between)), 20);
        assert_eq!(live_until(&at(&before_first)), 10);
        assert_eq!(live_until(&at(&after_all)), 30);

        // RPC reports archived entries with a TTL of 0: not a TTL to replay with.
        let ttl_key = LedgerKey::Ttl(LedgerKeyTtl {
            key_hash: Hash([1; 32]),
        });
        let archived = StoredEntry {
            entry: ttl(0, 3),
            live_until: Some(ARCHIVED),
        };
        let live = StoredEntry {
            live_until: Some(90),
            ..archived.clone()
        };
        assert_eq!(
            timeline.live_until_before(&ttl_key, &first, Some(&archived)),
            None
        );
        assert_eq!(
            timeline.live_until_before(&ttl_key, &first, Some(&live)),
            Some(90)
        );

        let empty = Timeline::new(BTreeSet::new());
        let old = ttl(40, 3);
        let new = ttl(40, 9);
        assert_eq!(
            empty.value_before(&key, &first, Some(&old), 5).1,
            Origin::Unmodified
        );
        assert_eq!(
            empty.value_before(&key, &first, Some(&new), 5).1,
            Origin::Approximate
        );
    }
}
