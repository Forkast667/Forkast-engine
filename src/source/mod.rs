//! Where ledger history and ledger entries come from.

mod datalake;
mod file;
mod rpc;

pub use datalake::DataLakeSource;
pub use file::{Bundle, BundleEntry, FileSource, BUNDLE_FORMAT};
pub use rpc::RpcSource;

use crate::error::Result;
use stellar_xdr::{Hash, LedgerCloseMeta, LedgerEntry, LedgerKey};

/// A ledger entry together with its TTL, when it has one. A `live_until` of 0
/// marks an archived entry, as Stellar RPC reports it.
#[derive(Clone, Debug)]
pub struct StoredEntry {
    pub entry: LedgerEntry,
    pub live_until: Option<u32>,
}

/// Read-only access to a network: recorded ledgers plus current ledger entries.
pub trait HistorySource {
    /// Passphrase of the network the history belongs to.
    fn network_passphrase(&self) -> Result<String>;

    /// Calls `visit` once per ledger in `from..=to`, in ascending order.
    fn ledgers(
        &self,
        from: u32,
        to: u32,
        visit: &mut dyn FnMut(LedgerCloseMeta) -> Result<()>,
    ) -> Result<()>;

    /// The ledger that contains a transaction, if the source can tell.
    fn ledger_of_transaction(&self, hash: &Hash) -> Result<Option<u32>>;

    /// The current value of each key. Keys with no live or archived entry are omitted.
    fn current_entries(&self, keys: &[LedgerKey]) -> Result<Vec<StoredEntry>>;
}
