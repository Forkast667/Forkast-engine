//! Serializable replay results.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const REPORT_FORMAT: &str = "forkast-report/1";

/// A value under the control run (`before`) and the target run (`after`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change<T> {
    pub before: T,
    pub after: T,
}

impl<T: PartialEq> Change<T> {
    pub fn new(before: T, after: T) -> Self {
        Self { before, after }
    }

    pub fn changed(&self) -> bool {
        self.before != self.after
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub format: String,
    pub network_passphrase: String,
    pub target: Target,
    pub ledgers: LedgerSpan,
    pub contracts: Vec<String>,
    pub summary: Summary,
    pub calls: Vec<CallDiff>,
    /// Transactions the control run could not reproduce. They are not diffed.
    pub unreliable: Vec<Unreliable>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub protocol: u32,
    pub host_version: String,
    /// Set when the target run used modified network settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_label: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerSpan {
    pub from: u32,
    pub to: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    /// Transactions that matched the plan.
    pub selected: usize,
    /// Transactions that passed the control check and were diffed.
    pub replayed: usize,
    pub unreliable: usize,
    pub changed: usize,
    pub new_failures: usize,
    pub fixed_failures: usize,
    pub result_changes: usize,
    pub fee_increases: usize,
    /// Largest per-call fee change in percent. Negative when every fee fell.
    #[serde(default)]
    pub max_fee_delta_percent: Option<f64>,
    /// Largest per-call fee change in stroops.
    #[serde(default)]
    pub max_fee_delta: Option<i64>,
    /// Totals over calls that succeeded in both runs.
    pub total_fee: Change<i64>,
    pub total_cpu: Change<u64>,
    /// `max_txs` stopped selection before the end of the range.
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CallDiff {
    pub tx_hash: String,
    pub ledger: u32,
    /// Protocol the ledger ran, and so the one the control run used.
    pub protocol: u32,
    pub contract: Option<String>,
    pub function: String,
    pub changed: bool,
    pub success: Change<bool>,
    pub error: Change<Option<String>>,
    /// Return value in stellar-xdr JSON form.
    pub result: Change<Option<Value>>,
    /// Number of contract events.
    pub events: Change<usize>,
    pub events_changed: bool,
    /// Read-write entries whose final value differs between the runs.
    pub state_changes: usize,
    pub cpu: Change<u64>,
    pub mem: Change<u64>,
    pub write_bytes: Change<u32>,
    /// Resource fee for the measured usage, in stroops.
    pub fee: Change<Option<i64>>,
    /// Network rules left out of both runs because the control run broke them
    /// although the transaction succeeded on chain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored_checks: Vec<String>,
    /// Footprint entries (or their TTL) whose pre-transaction value had to be guessed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approximated: Vec<String>,
}

impl CallDiff {
    pub fn fee_delta(&self) -> Option<i64> {
        Some(self.fee.after?.saturating_sub(self.fee.before?))
    }

    pub fn fee_delta_percent(&self) -> Option<f64> {
        let before = self.fee.before.filter(|b| *b > 0)?;
        Some(self.fee_delta()? as f64 * 100.0 / before as f64)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unreliable {
    pub tx_hash: String,
    pub ledger: u32,
    pub function: String,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approximated: Vec<String>,
}
