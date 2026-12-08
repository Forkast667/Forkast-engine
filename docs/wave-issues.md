# Starter Wave issues

Maintainers: copy these into GitHub issues, most valuable first. Every pull request
must say `Closes #<issue>`. Test command for all of them:

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## 1. Exact pre-state for read-only entries by ledger lookback (High, 200)

**Context.** An entry that was only read, and has been written since, is guessed from its
current value (`Origin::Approximate`), which often makes the control check fail.
**Scope.** Walk back through earlier `LedgerCloseMeta` until the last write of each such key,
with a `--lookback` bound.
**Hints.** `src/state.rs` (`Timeline`), `src/replay.rs` (second pass). Handle `Removed` and
`Restored` changes, evictions, and the bound running out.
**Done when.** A fixture with a later write to a read-only entry replays reliably, and
unresolved keys are still listed as approximated.

## 2. S3 and GCS access for the data lake source (High, 200)

**Context.** `DataLakeSource` reads only anonymous HTTPS and local directories.
**Scope.** Signed requests for private S3 and GCS buckets, credentials from the environment.
**Hints.** `src/source/datalake.rs`. Credentials and signed URLs must never reach errors.
**Done when.** Unit tests cover request signing with published test vectors, a local
directory test reads a generated zstd batch end to end, and the README documents setup.

## 3. Readable event and ledger entry diff (High, 200)

**Context.** Reports give event counts and the number of differing writes, not what differs.
**Scope.** Add per-event and per-key before/after values to `CallDiff`.
**Hints.** `src/diff.rs`, `src/report.rs`; render XDR with stellar-xdr's serde. Bound the size
of large values. Bump `REPORT_FORMAT` only for breaking changes.
**Done when.** A settings override that changes a write shows the key and both values.

## 4. Classify control check mismatches (Medium, 150)

**Context.** `Unreliable.reason` is free text, so users cannot group causes.
**Scope.** Add a `kind` (unsupported protocol, approximated state, result, writes, limits).
**Hints.** `check_control` in `src/replay.rs`. Prefer `approximated state` when a mismatch
coincides with a guessed entry.
**Done when.** Each kind has a test and appears in the JSON report.

## 5. Replay transactions in parallel (Medium, 150)

**Context.** Large ranges replay one transaction at a time.
**Scope.** Execute with a thread pool, keeping report order stable.
**Hints.** Host types are not `Send`; build them inside each worker. `Invocation` is plain data.
**Done when.** The report is identical with 1 and N threads, and a benchmark shows the speedup.

## 6. Cache current ledger entries and ledgers on disk (Medium, 150)

**Context.** RPC ledgers are fetched twice per run and again on every run.
**Scope.** A `CachingSource` wrapper around any `HistorySource`.
**Hints.** `src/source/mod.rs`. Ledgers are immutable; current entries and settings are not.
**Done when.** A counting fake source shows each ledger is fetched once.

## 7. Report fees for TTL extension and restore operations (Medium, 150)

**Context.** Only `InvokeHostFunction` is replayed, so a settings change that makes
`ExtendFootprintTtl` or `RestoreFootprint` dearer is not reported.
**Scope.** Select these operations when their footprint touches a selected contract, and
compare their computed rent and resource fee under both settings. No host execution is needed.
**Hints.** `soroban_parts` in `src/replay.rs`, `src/settings.rs`, `CallDiff` in `src/report.rs`.
**Done when.** A recorded testnet bundle holding one extension shows its fee under a settings
override, and is unchanged without one.
