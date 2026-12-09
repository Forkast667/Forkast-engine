# Engine API

Crate `forkast-engine` (not on crates.io yet; use a git dependency). Run `cargo doc --open` for the
full reference.

```toml
[dependencies]
forkast-engine = { git = "https://github.com/Forkast667/Forkast-engine" }
```

```rust,no_run
use forkast_engine::{replay, ReplayPlan, RpcSource};

let source = RpcSource::new(std::env::var("STELLAR_RPC_URL")?);
let latest = source.latest_ledger()?;
let plan = ReplayPlan {
    contracts: vec!["C...".parse()?],
    ledgers: Some(latest - 99..=latest),
    ..ReplayPlan::default()
};
let report = replay(&plan, &source)?;
println!("{} of {} calls changed", report.summary.changed, report.summary.replayed);
# Ok::<(), Box<dyn std::error::Error>>(())
```

| Item | Purpose |
|---|---|
| `replay`, `replay_with`, `replay_recording` | Run a plan; with progress callbacks; also return an offline `Bundle` |
| `ReplayPlan` | `contracts`, `ledgers`, `tx_hashes`, `target_protocol`, `settings_override`, `max_txs` |
| `HistorySource` | Trait: `network_passphrase`, `ledgers`, `ledger_of_transaction`, `current_entries` |
| `RpcSource`, `DataLakeSource`, `FileSource` | Built-in sources |
| `Report`, `CallDiff`, `Summary`, `Unreliable` | Results, serializable as `forkast-report/1` |
| `NetworkSettings`, `SettingsOverride` | `ConfigSettingEntry` values and proposed changes |
| `SUPPORTED_PROTOCOLS`, `host_version` | Linked hosts |

## Settings override

```json
{
  "label": "proposed CPU repricing",
  "cpu_cost_percent": 120,
  "mem_cost_percent": 100,
  "config_upgrade_set": "<base64 ConfigUpgradeSet XDR>",
  "entries": []
}
```

All fields are optional and apply to the target run only. `config_upgrade_set` is the XDR validators
vote on; `entries` holds `ConfigSettingEntry` values in stellar-xdr JSON, each replacing a whole
setting; the percent fields scale every term of a cost model.

## Sources

| Source | Ledgers from | Current entries from |
|---|---|---|
| `RpcSource` | `getLedgers` (server retention window) | `getLedgerEntries` |
| `DataLakeSource` | Galexie objects over anonymous HTTPS or a directory | an `RpcSource` on the same network |
| `FileSource` | a recorded bundle | the bundle |
