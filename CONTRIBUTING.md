# Contributing

Issues for Stellar Wave contributors are listed in [docs/wave-issues.md](docs/wave-issues.md).
Comment on an issue before starting, and put `Closes #<issue>` in the pull request.

## Setup

Rust 1.88 or later. No network access or Stellar account is needed for tests.

## Checks (CI runs the same)

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Guidelines

- Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `chore:`, `refactor:`, `ci:`).
- Keep the engine read-only. Never add signing or submission.
- Never put an RPC or data lake URL in an error or log message.
- Network parameters come from `ConfigSettingEntry`, never from constants.
- When behaviour changes, update the README and CHANGELOG.

## Adding a protocol

1. Add the `soroban-env-host` crate to `Cargo.toml` as `host_vNN` with an exact version.
2. Expand `host_executor!` for it and extend `SUPPORTED_PROTOCOLS` and `host_version` in `src/exec/mod.rs`.
3. Record a fixture from a network running that protocol.

## Test fixtures

`tests/fixtures` holds bundles of real ledgers; tests need no network.
`testnet.bundle.json` is the traffic of one run of Forkast-cli's `examples/testnet/run.sh`
(use its `bundle.json`, and put the contract ID in `contracts.txt`). `testnet-p29.bundle.json`
holds ledgers 5400000 to 5400005, recorded with `--source datalake` and `--record`.
`mainnet.bundle.json` holds mainnet ledger 65894147, recorded read-only through a public RPC server
with `forkast replay --contract CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA --from 65894147
--to 65894147 --record ...`.
