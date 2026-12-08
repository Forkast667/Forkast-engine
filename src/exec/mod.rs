//! Runs one host function under a chosen host version.
//!
//! Each linked host is labelled with the protocol it executes. Adding a new
//! protocol means adding its crate to `Cargo.toml` and updating this module.

use crate::error::{Error, Result};
use crate::settings::NetworkSettings;
use std::collections::BTreeMap;
use stellar_xdr::{ContractCostParams, Limits, WriteXdr};

mod host;

host::host_executor!(p29, host_v29);
host::host_executor!(p30, host_v30);

/// Protocols the engine can execute, ascending.
pub const SUPPORTED_PROTOCOLS: [u32; 2] = [29, 30];

/// The `soroban-env-host` version that runs `protocol`.
pub fn host_version(protocol: u32) -> Option<&'static str> {
    match protocol {
        29 => Some("29.0.2"),
        30 => Some("30.0.1"),
        _ => None,
    }
}

/// Everything the host needs, in protocol-independent form.
#[derive(Clone, Debug)]
pub struct Invocation {
    pub host_function: Vec<u8>,
    pub resources: Vec<u8>,
    pub restored_rw_indices: Vec<u32>,
    pub source_account: Vec<u8>,
    pub auth: Vec<Vec<u8>>,
    /// One item per footprint key: read-only keys first, then read-write.
    pub entries: Vec<InputEntry>,
    pub sequence: u32,
    pub close_time: u64,
    pub network_id: [u8; 32],
    pub base_reserve: u32,
    pub prng_seed: [u8; 32],
    pub tx_size: u32,
    pub declared: Declared,
    pub disk_read_entries: u32,
    pub write_entries: u32,
    pub footprint_entries: u32,
}

#[derive(Clone, Debug, Default)]
pub struct InputEntry {
    /// `LedgerEntry` XDR, or `None` when the key has no live entry.
    pub entry: Option<Vec<u8>>,
    pub live_until: Option<u32>,
}

/// Resource limits and fee the transaction declared.
#[derive(Clone, Copy, Debug)]
pub struct Declared {
    pub instructions: u32,
    pub disk_read_bytes: u32,
    pub write_bytes: u32,
    pub resource_fee: i64,
}

/// A network rule the transaction breaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// Stable name of the rule, such as `refundable fee`.
    pub rule: &'static str,
    pub detail: String,
}

/// What happened when the host function ran.
#[derive(Clone, Debug, Default)]
pub struct Execution {
    /// The host function returned successfully.
    pub host_success: bool,
    /// Host error, as `Error(Type, Code)`.
    pub host_error: Option<String>,
    /// Network limits or fee rules the transaction would break.
    pub violations: Vec<Violation>,
    /// `ScVal` XDR.
    pub return_value: Option<Vec<u8>>,
    /// `ContractEvent` XDR.
    pub events: Vec<Vec<u8>>,
    /// Read-write footprint after execution: `LedgerKey` XDR to new `LedgerEntry` XDR.
    pub writes: BTreeMap<Vec<u8>, Option<Vec<u8>>>,
    pub cpu: u64,
    pub mem: u64,
    pub write_bytes: u32,
    /// Resource fee for the measured usage, in stroops. Only set when the host succeeded.
    pub fee: Option<i64>,
}

impl Execution {
    /// Whether the transaction as submitted would succeed.
    pub fn success(&self) -> bool {
        self.host_success && self.violations.is_empty()
    }

    pub fn error(&self) -> Option<String> {
        let mut parts: Vec<String> = self.violations.iter().map(|v| v.detail.clone()).collect();
        if let Some(error) = &self.host_error {
            parts.insert(0, error.clone());
        }
        (!parts.is_empty()).then(|| parts.join("; "))
    }
}

/// Executes `invocation` as protocol `protocol` with the given network settings.
pub fn execute(
    protocol: u32,
    settings: &NetworkSettings,
    invocation: &Invocation,
) -> Result<Execution> {
    match protocol {
        29 => p29::execute(protocol, settings, invocation),
        30 => p30::execute(protocol, settings, invocation),
        other => Err(Error::Plan(format!(
            "no host linked for protocol {other}; supported: {SUPPORTED_PROTOCOLS:?}"
        ))),
    }
}

fn cost_params_xdr(params: &ContractCostParams, keep: usize) -> Result<Vec<u8>> {
    // A host only knows the cost types of its own protocol.
    let trimmed: Vec<_> = params.0.iter().take(keep).cloned().collect();
    Ok(ContractCostParams(trimmed.try_into()?).to_xdr(Limits::none())?)
}
