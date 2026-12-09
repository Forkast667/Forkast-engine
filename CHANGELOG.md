# Changelog

All notable changes are listed here. This project follows
[Semantic Versioning](https://semver.org).

## [Unreleased]

### Added

- Mainnet test fixture: ledger 65894147, 58 calls, all reproduced by the control run.
- GitBook documentation in `docs/` and `scripts/create-issues.sh`.

### Fixed

- Entries that are archived now (RPC `liveUntilLedgerSeq` 0) were treated as expired when the
  transaction ran, so the contract saw them as missing and the control check failed. Their TTL is
  now reported as approximated. In the protocol 29 fixture this raises the replayed calls from 1
  to 7 of 9.

## [0.1.0] - not yet tagged

- Replay Soroban transactions under `soroban-env-host` 29.0.2 and 30.0.1.
- History sources: Stellar RPC, Galexie data lake (HTTPS or directory), offline bundle.
- Pre-state reconstruction from ledger metadata, with approximated entries reported.
- Control check against the on-chain success hash and contract data writes.
- Diff of success, return value, events, writes, CPU, memory and resource fee.
- Network settings overrides for the target run.
