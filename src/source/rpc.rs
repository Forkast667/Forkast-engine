//! Stellar RPC (JSON-RPC) source. RPC only retains a recent window of ledgers
//! (see `getHealth.ledgerRetentionWindow`, typically about seven days).

use super::{HistorySource, StoredEntry};
use crate::error::{Error, Result};
use serde_json::{json, Value};
use std::time::Duration;
use stellar_xdr::{
    Hash, LedgerCloseMeta, LedgerEntry, LedgerEntryData, LedgerEntryExt, LedgerKey, Limits,
    ReadXdr, WriteXdr,
};

// Ledgers are large, so small pages keep each response within the timeout.
const LEDGER_PAGE: u32 = 10;
const KEY_PAGE: usize = 200;
const MAX_BODY: u64 = 512 * 1024 * 1024;
const ATTEMPTS: u32 = 4;

pub struct RpcSource {
    url: String,
    agent: ureq::Agent,
}

impl RpcSource {
    pub fn new(url: impl Into<String>) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(300)))
            .http_status_as_error(false)
            .build();
        Self {
            url: url.into(),
            agent: config.into(),
        }
    }

    fn call(&self, method: &'static str, params: Value) -> Result<Value> {
        let mut body = json!({ "jsonrpc": "2.0", "id": 1, "method": method });
        if !params.is_null() {
            body["params"] = params;
        }
        let fail = |message: String| Error::Rpc {
            method,
            message: message.replace(&self.url, "<rpc-url>"),
        };
        let mut last = String::new();
        for attempt in 0..ATTEMPTS {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(500 << attempt));
            }
            let mut response = match self.agent.post(&self.url).send_json(&body) {
                Ok(response) => response,
                Err(err) => {
                    last = err.to_string();
                    continue;
                }
            };
            let status = response.status().as_u16();
            if status == 429 || status >= 500 {
                last = format!("HTTP status {status}");
                continue;
            }
            if status >= 400 {
                return Err(fail(format!("HTTP status {status}")));
            }
            let reply: Value = match response
                .body_mut()
                .with_config()
                .limit(MAX_BODY)
                .read_json()
            {
                Ok(reply) => reply,
                Err(err) => {
                    last = err.to_string();
                    continue;
                }
            };
            if let Some(error) = reply.get("error") {
                let message = error["message"].as_str().unwrap_or("unknown error");
                return Err(fail(message.to_string()));
            }
            return reply
                .get("result")
                .cloned()
                .ok_or_else(|| fail("response has no result".into()));
        }
        Err(fail(last))
    }

    /// Sequence number of the newest ledger the RPC server has.
    pub fn latest_ledger(&self) -> Result<u32> {
        let result = self.call("getLatestLedger", Value::Null)?;
        as_u32(&result["sequence"]).ok_or_else(|| Error::Rpc {
            method: "getLatestLedger",
            message: "missing sequence".into(),
        })
    }
}

fn as_u32(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
}

fn field<'a>(method: &'static str, value: &'a Value, name: &str) -> Result<&'a str> {
    value[name].as_str().ok_or_else(|| Error::Rpc {
        method,
        message: format!("missing field {name}"),
    })
}

impl HistorySource for RpcSource {
    fn network_passphrase(&self) -> Result<String> {
        let result = self.call("getNetwork", Value::Null)?;
        field("getNetwork", &result, "passphrase").map(str::to_string)
    }

    fn ledgers(
        &self,
        from: u32,
        to: u32,
        visit: &mut dyn FnMut(LedgerCloseMeta) -> Result<()>,
    ) -> Result<()> {
        let mut next = from;
        while next <= to {
            let limit = LEDGER_PAGE.min(to - next + 1);
            let result = self.call(
                "getLedgers",
                json!({ "startLedger": next, "pagination": { "limit": limit } }),
            )?;
            let page = result["ledgers"].as_array().ok_or_else(|| Error::Rpc {
                method: "getLedgers",
                message: "missing ledgers".into(),
            })?;
            let before = next;
            for ledger in page {
                if next > to || as_u32(&ledger["sequence"]) != Some(next) {
                    break;
                }
                let xdr = field("getLedgers", ledger, "metadataXdr")?;
                visit(LedgerCloseMeta::from_xdr_base64(xdr, Limits::none())?)?;
                next += 1;
            }
            if next == before {
                return Err(Error::Rpc {
                    method: "getLedgers",
                    message: format!("ledger {next} is not available"),
                });
            }
        }
        Ok(())
    }

    fn ledger_of_transaction(&self, hash: &Hash) -> Result<Option<u32>> {
        let result = self.call("getTransaction", json!({ "hash": hash.to_string() }))?;
        Ok(match result["status"].as_str() {
            Some("SUCCESS") | Some("FAILED") => as_u32(&result["ledger"]),
            _ => None,
        })
    }

    fn current_entries(&self, keys: &[LedgerKey]) -> Result<Vec<StoredEntry>> {
        let mut entries = Vec::new();
        for chunk in keys.chunks(KEY_PAGE) {
            let encoded = chunk
                .iter()
                .map(|k| k.to_xdr_base64(Limits::none()))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let result = self.call("getLedgerEntries", json!({ "keys": encoded }))?;
            for item in result["entries"].as_array().into_iter().flatten() {
                let data = LedgerEntryData::from_xdr_base64(
                    field("getLedgerEntries", item, "xdr")?,
                    Limits::none(),
                )?;
                let ext = match item["extXdr"].as_str() {
                    Some(xdr) => LedgerEntryExt::from_xdr_base64(xdr, Limits::none())?,
                    None => LedgerEntryExt::V0,
                };
                entries.push(StoredEntry {
                    entry: LedgerEntry {
                        last_modified_ledger_seq: as_u32(&item["lastModifiedLedgerSeq"])
                            .unwrap_or(0),
                        data,
                        ext,
                    },
                    live_until: as_u32(&item["liveUntilLedgerSeq"]),
                });
            }
        }
        Ok(entries)
    }
}
