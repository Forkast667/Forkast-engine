//! Replays a contract's recent traffic from a live RPC server and prints JSON.
//!
//! `STELLAR_RPC_URL=... cargo run --release --example rpc -- <CONTRACT_ID> [LEDGERS]`

use forkast_engine::{replay, ReplayPlan, RpcSource};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let contract = args.next().ok_or("usage: rpc <CONTRACT_ID> [LEDGERS]")?;
    let count: u32 = args.next().map_or(Ok(100), |n| n.parse())?;

    let source = RpcSource::new(std::env::var("STELLAR_RPC_URL")?);
    let latest = source.latest_ledger()?;
    let plan = ReplayPlan {
        contracts: vec![contract.parse()?],
        ledgers: Some(latest.saturating_sub(count.saturating_sub(1)).max(1)..=latest),
        ..ReplayPlan::default()
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&replay(&plan, &source)?)?
    );
    Ok(())
}
