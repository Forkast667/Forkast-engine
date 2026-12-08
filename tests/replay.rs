//! Replays a recorded slice of real testnet traffic, offline.

use forkast_engine::{
    replay, replay_recording, Error, FileSource, ReplayPlan, Report, SettingsOverride,
};

const BUNDLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/testnet.bundle.json"
);

fn source() -> FileSource {
    FileSource::open(BUNDLE).expect("fixture bundle")
}

/// Every transaction in the bundle, selected by the contract it invokes.
fn plan(source: &FileSource) -> ReplayPlan {
    let (from, to) = source.range().expect("fixture has ledgers");
    let contracts = std::fs::read_to_string(BUNDLE.replace("testnet.bundle.json", "contracts.txt"))
        .expect("fixture contract list")
        .split_whitespace()
        .map(|c| c.parse().expect("contract ID"))
        .collect();
    ReplayPlan {
        contracts,
        ledgers: Some(from..=to),
        ..ReplayPlan::default()
    }
}

fn run(change: impl FnOnce(&mut ReplayPlan)) -> Report {
    let source = source();
    let mut plan = plan(&source);
    change(&mut plan);
    replay(&plan, &source).expect("replay")
}

#[test]
fn control_run_reproduces_every_recorded_transaction() {
    let report = run(|_| {});
    assert!(report.summary.selected > 0, "fixture selects nothing");
    assert_eq!(report.unreliable, vec![], "control check mismatches");
    assert_eq!(report.summary.replayed, report.summary.selected);
}

#[test]
fn diff_of_a_protocol_against_itself_is_empty() {
    let report = run(|plan| plan.target_protocol = Some(30));
    assert!(report.summary.replayed > 0);
    assert_eq!(report.summary.changed, 0);
    for call in &report.calls {
        assert!(!call.changed, "{} differs from itself", call.tx_hash);
        assert_eq!(call.cpu.before, call.cpu.after);
        assert_eq!(call.fee.before, call.fee.after);
    }
}

#[test]
fn an_older_host_runs_the_same_inputs() {
    let report = run(|plan| plan.target_protocol = Some(29));
    assert_eq!(report.target.protocol, 29);
    assert_eq!(report.target.host_version, "29.0.2");
    assert_eq!(report.summary.replayed, report.summary.selected);
}

#[test]
fn dearer_cost_models_show_up_as_resource_changes() {
    let report = run(|plan| {
        plan.settings_override = SettingsOverride {
            label: Some("cpu x1.1".into()),
            cpu_cost_percent: Some(110),
            ..SettingsOverride::default()
        };
    });
    assert_eq!(report.target.settings_label.as_deref(), Some("cpu x1.1"));
    assert_eq!(report.summary.changed, report.summary.replayed);
    for call in &report.calls {
        assert!(
            call.cpu.after > call.cpu.before || !call.success.after,
            "{}: cpu did not rise",
            call.tx_hash
        );
    }
}

#[test]
fn extreme_cost_models_produce_new_failures() {
    let report = run(|plan| {
        plan.settings_override.cpu_cost_percent = Some(100_000);
    });
    assert!(report.summary.new_failures > 0);
    let failed = report
        .calls
        .iter()
        .find(|c| c.success.before && !c.success.after)
        .expect("a new failure");
    assert!(failed.error.after.is_some());
}

#[test]
fn recording_a_replay_reproduces_it() {
    let source = source();
    let plan = plan(&source);
    let (first, bundle) = replay_recording(&plan, &source, &mut |_| {}).expect("record");
    let again = FileSource::from_bundle(&bundle).expect("bundle");
    assert_eq!(replay(&plan, &again).expect("replay"), first);
}

#[test]
fn replaying_by_hash_selects_exactly_that_transaction() {
    let all = run(|_| {});
    let wanted = all.calls[0].tx_hash.clone();
    let report = run(|plan| {
        plan.ledgers = None;
        plan.contracts.clear();
        plan.tx_hashes = vec![wanted.parse().expect("hash")];
    });
    assert_eq!(report.summary.selected, 1);
    assert_eq!(report.calls[0].tx_hash, wanted);
}

#[test]
fn max_txs_truncates_and_says_so() {
    let report = run(|plan| plan.max_txs = 1);
    assert_eq!(report.summary.selected, 1);
    assert!(report.summary.truncated);
}

#[test]
fn invalid_plans_are_rejected() {
    let source = source();
    let empty = replay(&ReplayPlan::default(), &source);
    assert!(matches!(empty, Err(Error::Plan(_))));
    let unsupported = ReplayPlan {
        target_protocol: Some(99),
        ..plan(&source)
    };
    assert!(matches!(replay(&unsupported, &source), Err(Error::Plan(_))));
}

#[test]
fn a_failure_recorded_on_chain_is_reproduced() {
    let report = run(|_| {});
    let failed: Vec<_> = report.calls.iter().filter(|c| !c.success.before).collect();
    assert_eq!(failed.len(), 1, "the bundle holds one failed claim");
    assert_eq!(failed[0].function, "claim");
    assert!(!failed[0].success.after);
}

/// Real testnet ledgers from before the protocol 30 upgrade, recorded through
/// the data lake source, invoking the native asset contract.
#[test]
fn protocol_29_history_is_replayed_under_protocol_30() {
    let source = FileSource::open(BUNDLE.replace("testnet.bundle.json", "testnet-p29.bundle.json"))
        .expect("protocol 29 bundle");
    let (from, to) = source.range().expect("fixture has ledgers");
    let native = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
    let plan = ReplayPlan {
        contracts: vec![native.parse().expect("contract ID")],
        ledgers: Some(from..=to),
        ..ReplayPlan::default()
    };
    let report = replay(&plan, &source).expect("replay");
    assert_eq!(report.target.protocol, 30);
    assert!(
        report.summary.replayed > 0,
        "nothing passed the control check"
    );
    assert!(report.calls.iter().all(|c| c.protocol == 29));
    assert_eq!(
        report.summary.replayed + report.summary.unreliable,
        report.summary.selected
    );
}
