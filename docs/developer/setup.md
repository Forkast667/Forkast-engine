# Setup and architecture

## Setup

Rust 1.88 or later. Tests need no network and no Stellar account; they replay bundles in
`tests/fixtures`. Clone the engine next to the CLI if you work on both: the CLI uses it as a path
dependency (`../Forkast-engine`).

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run --release --example offline
```

| Variable | Used by | Meaning |
|---|---|---|
| `STELLAR_RPC_URL` | CLI, `examples/rpc.rs` | RPC endpoint |
| `FORKAST_DATALAKE_URL` | CLI | Galexie data lake URL or directory |
| `FORKAST_LOG` | CLI | `tracing` filter, e.g. `forkast=debug` |

## Architecture

```mermaid
flowchart LR
  A[ReplayPlan] --> B[HistorySource<br/>RPC / data lake / file]
  B --> C[Timeline<br/>writes in apply order]
  C --> D[Pre-state per transaction]
  D --> E1[Control run<br/>host of the ledger's protocol]
  D --> E2[Target run<br/>target host + settings override]
  E1 --> F[Control check]
  F --> G[Diff]
  E2 --> G
  G --> H[Report]
```

| Module | Responsibility |
|---|---|
| `src/replay.rs` | Selection, both scans, pre-state assembly, control check, report |
| `src/history.rs` | `LedgerCloseMeta` view in apply order, transaction hashes, PRNG seed, bundle trimming |
| `src/state.rs` | `Timeline` of writes, pre-state and TTL resolution |
| `src/exec/` | One executor body expanded per linked `soroban-env-host` (`host_v29`, `host_v30`) |
| `src/settings.rs` | `ConfigSettingEntry` values and overrides |
| `src/diff.rs`, `src/report.rs` | Differences and serializable report |
| `src/source/` | `rpc.rs`, `datalake.rs`, `file.rs` |

## Adding a protocol

1. Add `soroban-env-host` to `Cargo.toml` as `host_vNN` with an exact version.
2. Expand `host_executor!` for it and extend `SUPPORTED_PROTOCOLS` and `host_version` in
   `src/exec/mod.rs`.
3. Record a fixture from a network running that protocol (`forkast ... --record`).

## Recording fixtures

`tests/fixtures/testnet.bundle.json` comes from one run of Forkast-cli's `examples/testnet/run.sh`
(contract ID in `contracts.txt`). `testnet-p29.bundle.json` holds testnet ledgers 5400000 to 5400005,
recorded with `--source datalake` and `--record`. `mainnet.bundle.json` holds mainnet ledger 65894147
(58 calls using the native asset contract's data), recorded read-only through public RPC.
