//! Offline replay inputs: the ledgers and ledger entries one replay needed.
//! Bundles are written by [`crate::replay_recording`].

use super::{HistorySource, StoredEntry};
use crate::error::{Error, Result};
use crate::history::{network_id, LedgerView};
use crate::state::key_of;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use stellar_xdr::{Hash, LedgerCloseMeta, LedgerEntry, LedgerKey, Limits, ReadXdr};

pub const BUNDLE_FORMAT: &str = "forkast-bundle/1";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bundle {
    pub format: String,
    pub network_passphrase: String,
    /// Base64 `LedgerCloseMeta`, ascending. Ledgers with nothing relevant are omitted.
    pub ledgers: Vec<String>,
    /// Current ledger entries as they were when the bundle was recorded.
    pub entries: Vec<BundleEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BundleEntry {
    /// Base64 `LedgerEntry`.
    pub xdr: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub live_until: Option<u32>,
}

pub struct FileSource {
    passphrase: String,
    ledgers: BTreeMap<u32, LedgerCloseMeta>,
    entries: BTreeMap<LedgerKey, StoredEntry>,
}

impl FileSource {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let text = std::fs::read_to_string(path.as_ref())
            .map_err(|e| Error::Source(format!("cannot read bundle: {e}")))?;
        Self::from_bundle(&serde_json::from_str(&text)?)
    }

    pub fn from_bundle(bundle: &Bundle) -> Result<Self> {
        if bundle.format != BUNDLE_FORMAT {
            return Err(Error::Source(format!(
                "unsupported bundle format {:?}",
                bundle.format
            )));
        }
        let mut ledgers = BTreeMap::new();
        for xdr in &bundle.ledgers {
            let meta = LedgerCloseMeta::from_xdr_base64(xdr, Limits::none())?;
            ledgers.insert(LedgerView::sequence_of(&meta), meta);
        }
        let mut entries = BTreeMap::new();
        for item in &bundle.entries {
            let entry = LedgerEntry::from_xdr_base64(&item.xdr, Limits::none())?;
            entries.insert(
                key_of(&entry),
                StoredEntry {
                    entry,
                    live_until: item.live_until,
                },
            );
        }
        Ok(Self {
            passphrase: bundle.network_passphrase.clone(),
            ledgers,
            entries,
        })
    }

    /// First and last recorded ledger.
    pub fn range(&self) -> Option<(u32, u32)> {
        Some((
            *self.ledgers.keys().next()?,
            *self.ledgers.keys().next_back()?,
        ))
    }
}

impl HistorySource for FileSource {
    fn network_passphrase(&self) -> Result<String> {
        Ok(self.passphrase.clone())
    }

    fn ledgers(
        &self,
        from: u32,
        to: u32,
        visit: &mut dyn FnMut(LedgerCloseMeta) -> Result<()>,
    ) -> Result<()> {
        for meta in self.ledgers.range(from..=to).map(|(_, m)| m) {
            visit(meta.clone())?;
        }
        Ok(())
    }

    fn ledger_of_transaction(&self, hash: &Hash) -> Result<Option<u32>> {
        let network = network_id(&self.passphrase);
        for (sequence, meta) in &self.ledgers {
            let view = LedgerView::new(meta, &network)?;
            if view.txs.iter().any(|tx| tx.hash == *hash) {
                return Ok(Some(*sequence));
            }
        }
        Ok(None)
    }

    fn current_entries(&self, keys: &[LedgerKey]) -> Result<Vec<StoredEntry>> {
        Ok(keys
            .iter()
            .filter_map(|k| self.entries.get(k).cloned())
            .collect())
    }
}
