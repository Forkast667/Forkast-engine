//! Compares the control run with the target run.

use crate::exec::Execution;
use crate::report::{CallDiff, Change, Summary};
use serde_json::Value;
use std::collections::BTreeSet;
use stellar_xdr::{Limits, ReadXdr, ScVal};

/// Identity of the replayed transaction.
pub(crate) struct Call {
    pub tx_hash: String,
    pub ledger: u32,
    pub protocol: u32,
    pub contract: Option<String>,
    pub function: String,
    pub approximated: Vec<String>,
    pub ignored_checks: Vec<String>,
}

fn render(value: Option<&Vec<u8>>) -> Option<Value> {
    let value = ScVal::from_xdr(value?, Limits::none()).ok()?;
    serde_json::to_value(value).ok()
}

pub(crate) fn compare(call: Call, control: &Execution, target: &Execution) -> CallDiff {
    let state_changes = control
        .writes
        .keys()
        .chain(target.writes.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|key| control.writes.get(*key) != target.writes.get(*key))
        .count();
    let success = Change::new(control.success(), target.success());
    let error = Change::new(control.error(), target.error());
    let result = Change::new(
        render(control.return_value.as_ref()),
        render(target.return_value.as_ref()),
    );
    let events = Change::new(control.events.len(), target.events.len());
    let events_changed = control.events != target.events;
    let cpu = Change::new(control.cpu, target.cpu);
    let mem = Change::new(control.mem, target.mem);
    let write_bytes = Change::new(control.write_bytes, target.write_bytes);
    let fee = Change::new(control.fee, target.fee);
    let changed = success.changed()
        || error.changed()
        || control.return_value != target.return_value
        || events_changed
        || state_changes > 0
        || cpu.changed()
        || mem.changed()
        || write_bytes.changed()
        || fee.changed();
    CallDiff {
        tx_hash: call.tx_hash,
        ledger: call.ledger,
        protocol: call.protocol,
        contract: call.contract,
        function: call.function,
        changed,
        success,
        error,
        result,
        events,
        events_changed,
        state_changes,
        cpu,
        mem,
        write_bytes,
        fee,
        approximated: call.approximated,
        ignored_checks: call.ignored_checks,
    }
}

pub(crate) fn summarize(
    selected: usize,
    unreliable: usize,
    truncated: bool,
    calls: &[CallDiff],
) -> Summary {
    let mut summary = Summary {
        selected,
        unreliable,
        truncated,
        replayed: calls.len(),
        ..Summary::default()
    };
    for call in calls {
        summary.changed += usize::from(call.changed);
        summary.new_failures += usize::from(call.success.before && !call.success.after);
        summary.fixed_failures += usize::from(!call.success.before && call.success.after);
        summary.result_changes += usize::from(call.result.changed());
        if let Some(delta) = call.fee_delta() {
            summary.fee_increases += usize::from(delta > 0);
            summary.max_fee_delta = Some(summary.max_fee_delta.map_or(delta, |m| m.max(delta)));
        }
        if let Some(percent) = call.fee_delta_percent() {
            let max = summary.max_fee_delta_percent;
            summary.max_fee_delta_percent = Some(max.map_or(percent, |m| m.max(percent)));
        }
        if call.success.before && call.success.after {
            summary.total_fee.before += call.fee.before.unwrap_or(0);
            summary.total_fee.after += call.fee.after.unwrap_or(0);
            summary.total_cpu.before += call.cpu.before;
            summary.total_cpu.after += call.cpu.after;
        }
    }
    summary
}
