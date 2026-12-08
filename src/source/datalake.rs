//! Galexie data lake source (one or more `LedgerCloseMeta` per zstd object),
//! read over anonymous HTTPS or from a local directory. Ledger entries that are
//! not part of the history still come from an RPC server.

use super::{HistorySource, RpcSource, StoredEntry};
use crate::error::{Error, Result};
use serde_json::Value;
use std::io::Read;
use std::time::Duration;
use stellar_xdr::{Hash, LedgerCloseMeta, LedgerCloseMetaBatch, LedgerKey, Limits, ReadXdr};

const MAX_OBJECT: u64 = 256 * 1024 * 1024;

pub struct DataLakeSource {
    base: String,
    state: RpcSource,
    agent: ureq::Agent,
}

#[derive(Clone, Copy)]
struct Layout {
    ledgers_per_batch: u32,
    batches_per_partition: u32,
}

impl Layout {
    /// Object path of the batch holding `sequence`, as written by Galexie.
    fn object_path(self, sequence: u32) -> String {
        let batch = sequence - sequence % self.ledgers_per_batch;
        let mut path = String::new();
        if self.batches_per_partition > 1 {
            let size = self
                .ledgers_per_batch
                .saturating_mul(self.batches_per_partition);
            let start = sequence - sequence % size;
            path.push_str(&format!(
                "{:08X}--{}-{}/",
                u32::MAX - start,
                start,
                start + (size - 1)
            ));
        }
        path.push_str(&format!("{:08X}--{}", u32::MAX - batch, batch));
        if self.ledgers_per_batch > 1 {
            path.push_str(&format!("-{}", batch + self.ledgers_per_batch - 1));
        }
        path.push_str(".xdr.zst");
        path
    }
}

impl DataLakeSource {
    /// `base` is the HTTPS URL or directory that contains `.config.json`.
    pub fn new(base: impl Into<String>, state: RpcSource) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .build();
        Self {
            base: base.into().trim_end_matches('/').to_string(),
            state,
            agent: config.into(),
        }
    }

    fn read(&self, path: &str) -> Result<Vec<u8>> {
        let fail = |message: String| {
            Error::Source(format!(
                "data lake object {path}: {}",
                message.replace(&self.base, "<data-lake>")
            ))
        };
        if self.base.starts_with("https://") || self.base.starts_with("http://") {
            let mut response = self
                .agent
                .get(format!("{}/{path}", self.base))
                .call()
                .map_err(|e| fail(e.to_string()))?;
            response
                .body_mut()
                .with_config()
                .limit(MAX_OBJECT)
                .read_to_vec()
                .map_err(|e| fail(e.to_string()))
        } else {
            std::fs::read(std::path::Path::new(&self.base).join(path))
                .map_err(|e| fail(e.to_string()))
        }
    }

    fn config(&self) -> Result<(Layout, String)> {
        let config: Value = serde_json::from_slice(&self.read(".config.json")?)?;
        let number = |name: &str| {
            config[name]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| *v > 0)
                .ok_or_else(|| Error::Source(format!("data lake config has no valid {name}")))
        };
        if config["compression"].as_str() != Some("zstd") {
            return Err(Error::Source("data lake compression must be zstd".into()));
        }
        let passphrase = config["networkPassphrase"]
            .as_str()
            .ok_or_else(|| Error::Source("data lake config has no networkPassphrase".into()))?;
        let layout = Layout {
            ledgers_per_batch: number("ledgersPerBatch")?,
            batches_per_partition: number("batchesPerPartition")?,
        };
        Ok((layout, passphrase.to_string()))
    }
}

fn decompress(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(bytes)
        .map_err(|e| Error::Source(format!("zstd: {e}")))?;
    let mut out = Vec::new();
    decoder
        .by_ref()
        .take(MAX_OBJECT)
        .read_to_end(&mut out)
        .map_err(|e| Error::Source(format!("zstd: {e}")))?;
    Ok(out)
}

impl HistorySource for DataLakeSource {
    fn network_passphrase(&self) -> Result<String> {
        let (_, passphrase) = self.config()?;
        if self.state.network_passphrase()? != passphrase {
            return Err(Error::Source(
                "data lake and RPC server are on different networks".into(),
            ));
        }
        Ok(passphrase)
    }

    fn ledgers(
        &self,
        from: u32,
        to: u32,
        visit: &mut dyn FnMut(LedgerCloseMeta) -> Result<()>,
    ) -> Result<()> {
        let (layout, _) = self.config()?;
        let mut next = from;
        while next <= to {
            let bytes = decompress(&self.read(&layout.object_path(next))?)?;
            let batch = LedgerCloseMetaBatch::from_xdr(bytes, Limits::none())?;
            let before = next;
            for (offset, meta) in batch.ledger_close_metas.iter().enumerate() {
                if next <= to && batch.start_sequence + offset as u32 == next {
                    visit(meta.clone())?;
                    next += 1;
                }
            }
            if next == before {
                return Err(Error::Source(format!(
                    "data lake batch does not contain ledger {next}"
                )));
            }
        }
        Ok(())
    }

    fn ledger_of_transaction(&self, hash: &Hash) -> Result<Option<u32>> {
        self.state.ledger_of_transaction(hash)
    }

    fn current_entries(&self, keys: &[LedgerKey]) -> Result<Vec<StoredEntry>> {
        self.state.current_entries(keys)
    }
}

#[cfg(test)]
mod tests {
    use super::Layout;

    #[test]
    fn object_paths_match_the_public_galexie_layout() {
        let public = Layout {
            ledgers_per_batch: 1,
            batches_per_partition: 64_000,
        };
        assert_eq!(
            public.object_path(6_080_001),
            "FFA339FF--6080000-6143999/FFA339FE--6080001.xdr.zst"
        );
        let batched = Layout {
            ledgers_per_batch: 2,
            batches_per_partition: 1,
        };
        assert_eq!(batched.object_path(5), "FFFFFFFB--4-5.xdr.zst");
    }
}
