//! Replays the recorded testnet fixture against protocol 29 and a CPU repricing.
//!
//! `cargo run --release --example offline`

use forkast_engine::{replay, FileSource, ReplayPlan, SettingsOverride};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let source = FileSource::open(format!("{fixtures}/testnet.bundle.json"))?;
    let (from, to) = source.range().ok_or("empty bundle")?;
    let contracts = std::fs::read_to_string(format!("{fixtures}/contracts.txt"))?
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()?;

    let mut plan = ReplayPlan {
        contracts,
        ledgers: Some(from..=to),
        target_protocol: Some(29),
        ..ReplayPlan::default()
    };
    print("protocol 29", &replay(&plan, &source)?);

    plan.target_protocol = Some(30);
    plan.settings_override = SettingsOverride {
        cpu_cost_percent: Some(120),
        ..SettingsOverride::default()
    };
    print("CPU cost +20%", &replay(&plan, &source)?);
    Ok(())
}

fn print(name: &str, report: &forkast_engine::Report) {
    let s = &report.summary;
    println!(
        "{name}: replayed {}, unreliable {}, changed {}, new failures {}, fees {} -> {}",
        s.replayed, s.unreliable, s.changed, s.new_failures, s.total_fee.before, s.total_fee.after
    );
}
