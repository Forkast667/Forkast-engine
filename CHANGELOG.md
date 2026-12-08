# Changelog

All notable changes are listed here. This project follows
[Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.1.0] - not yet tagged

- Replay Soroban transactions under `soroban-env-host` 29.0.2 and 30.0.1.
- History sources: Stellar RPC, Galexie data lake (HTTPS or directory), offline bundle.
- Pre-state reconstruction from ledger metadata, with approximated entries reported.
- Control check against the on-chain success hash and contract data writes.
- Diff of success, return value, events, writes, CPU, memory and resource fee.
- Network settings overrides for the target run.
