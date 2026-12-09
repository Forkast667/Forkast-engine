# forkast-engine

**Documentation:** <https://joseph-6.gitbook.io/forkast-documentation/>

Replay a Soroban contract's real traffic under another protocol or other network settings, and diff the results and fees.

## Why it matters for Stellar

Protocol upgrades and settings votes can change cost models, host function behaviour and limits.
Contract teams usually find out after the vote. This library answers "what happens to the calls my
users already made?" before it.

## How it works

1. Select `InvokeHostFunction` transactions by contract and ledger range, or by hash.
2. Rebuild the ledger entries each one saw, from `LedgerCloseMeta`, then from current state.
3. **Control run:** execute under the protocol the ledger really used. The success flag, the
   on-chain success hash (return value and events) and contract data writes must match.
   Otherwise the transaction is listed as `unreliable` and excluded.
4. **Target run:** execute the same inputs under the target host and settings.
5. Report differences in success, return value, events, writes, CPU, memory and resource fee.

It is read-only. It never signs or submits anything.

## Install

Not published to crates.io yet. Use a git or path dependency:

```toml
[dependencies]
forkast-engine = { git = "https://github.com/Forkast667/Forkast-engine" }
```

Needs Rust 1.88 or later. For a command line, use
[Forkast-cli](https://github.com/Forkast667/Forkast-cli).

## Quick start

Offline, against the recorded testnet fixture:

```sh
cargo run --release --example offline
```

Against a live RPC server (recent ledgers only):

```sh
export STELLAR_RPC_URL=<your testnet RPC URL>
cargo run --release --example rpc -- <CONTRACT_ID> 100
```

```rust,no_run
use forkast_engine::{replay, ReplayPlan, RpcSource};

let source = RpcSource::new(std::env::var("STELLAR_RPC_URL")?);
let plan = ReplayPlan {
    contracts: vec!["CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC".parse()?],
    ledgers: Some(100..=200),
    ..ReplayPlan::default()
};
let report = replay(&plan, &source)?;
println!("{} of {} calls changed", report.summary.changed, report.summary.replayed);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## API

Run `cargo doc --open` for the full reference.

| Item | Purpose |
|---|---|
| `replay`, `replay_with`, `replay_recording` | Run a plan; with progress; also produce an offline bundle |
| `ReplayPlan` | Contracts, ledgers, transaction hashes, target protocol, settings override, limit |
| `RpcSource`, `DataLakeSource`, `FileSource` | Built-in `HistorySource` implementations |
| `Report`, `CallDiff`, `Summary`, `Unreliable` | Serializable results (`forkast-report/1`) |
| `NetworkSettings`, `SettingsOverride` | Network `ConfigSettingEntry` values and proposed changes |

## Configuration

| `ReplayPlan` field | Default | Meaning |
|---|---|---|
| `contracts` | empty | Keep transactions that invoke, or use data of, these contracts |
| `ledgers` | none | Inclusive range; optional with `tx_hashes` |
| `tx_hashes` | empty | Replay only these transactions |
| `target_protocol` | newest linked host | 29 or 30 |
| `settings_override` | none | Applied to the target run only |
| `max_txs` | 5000 | Selection stops here and the report says `truncated` |

A settings override is JSON:

```json
{
  "label": "proposed CPU repricing",
  "cpu_cost_percent": 120,
  "mem_cost_percent": 100,
  "config_upgrade_set": "<base64 ConfigUpgradeSet XDR>",
  "entries": []
}
```

All fields are optional. `config_upgrade_set` is the XDR validators vote on, `entries` holds
`ConfigSettingEntry` values in stellar-xdr JSON, and the percent fields scale whole cost models.

## Sources

| Source | Notes |
|---|---|
| RPC | `getLedgers`, `getLedgerEntries`, `getTransaction`. History is limited to the server's retention window |
| Data lake | Galexie layout over anonymous HTTPS or a local directory; current entries still come from RPC. Run by hand against the public testnet lake; CI only unit tests the object paths and replays a recorded bundle |
| File | A bundle written by `replay_recording`; used by the tests |

## Compatibility

| Component | Version |
|---|---|
| Protocols executed | 29 (`soroban-env-host` 29.0.2), 30 (`soroban-env-host` 30.0.1) |
| XDR | `stellar-xdr` 30.0.0 |

No host for a protocol after 30 existed when this was written. Until one is added, compare
30 against 29, or against proposed settings.

## Tested on real traffic

| Fixture | Network | Selected | Passed the control check |
|---|---|---|---|
| `testnet.bundle.json` | testnet, protocol 30, example contract | 7 | 7 |
| `testnet-p29.bundle.json` | testnet, protocol 29, data lake | 9 | 7 |
| `mainnet.bundle.json` | mainnet ledger 65894147, protocol 30 | 58 | 58 |

On 2026-12-08 a read-only replay of 20 recent mainnet ledgers (native asset contract, public RPC)
reproduced 98 of 98 calls. Under a 20% CPU repricing none failed; total resource fee rose from
240,024 to 245,906 stroops (+2.5%), at most +3.9% for one call.

## Limitations

- **Older history.** In the recorded protocol 29 data lake fixture
  (`tests/fixtures/testnet-p29.bundle.json`, native asset contract filter), 7 of 9 selected
  transactions pass the control check. The other two read temporary entries that have expired
  and been deleted since; they are listed as `unreliable`. Entries that have expired or been
  removed since cannot always be rebuilt, or even detected as missing. Entries that are archived
  now are used with their archived value; their TTL at the time is unknown and is reported in
  `approximated`.
- **Settings are today's.** RPC does not serve historical network settings, so a transaction that
  ran under different settings may fail the control check.
- **Pre-state can be approximate.** Entries read by a transaction and written after it are guessed
  from current state and listed in `approximated`.
- **Fees** are computed from measured usage and network settings. They are for comparing runs, not
  the amount charged on chain.
- **CPU and memory** are what this host metered; module compilation is not charged to the call.
- Disk read bytes are taken from the transaction's declaration.
- Only `InvokeHostFunction` is replayed, not footprint TTL extension or restore operations.

## Security

Read-only, no keys. RPC and data lake URLs are removed from error messages.
Reports and bundles contain public ledger data only. See [SECURITY.md](SECURITY.md).

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/wave-issues.md](docs/wave-issues.md). Apache-2.0.

## Maintainers

| GitHub |
| --- |
| [precious1joe](https://github.com/precious1joe) |

## Contributors

[![Contributors](https://contrib.rocks/image?repo=Forkast667/Forkast-engine)](https://github.com/Forkast667/Forkast-engine/graphs/contributors)
