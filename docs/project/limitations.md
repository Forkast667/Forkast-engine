# Limitations and roadmap

## Limitations

* **No protocol 31 host yet.** Linked hosts: protocol 29 (`soroban-env-host` 29.0.2) and 30 (30.0.1).
* **Older history.** In the protocol 29 data lake fixture, 7 of 9 selected
  transactions pass the control check. The other two read temporary entries that expired and were
  deleted later; Forkast cannot see that they existed.
* **Settings are today's.** RPC does not serve historical network settings.
* **Pre-state can be approximate.** Entries written after the transaction are guessed from current
  state and listed in `approximated`, as are TTLs of entries that are archived now.
* **Fees** are computed from measured usage for comparison; they are not the fee charged on chain.
* **CPU and memory** are what this host metered; module compilation is not charged to the call.
* Disk read bytes are taken from the transaction's declaration.
* Only `InvokeHostFunction` is replayed, not `ExtendFootprintTTL` or `RestoreFootprint`.
* RPC history is limited to the server's retention window (120,960 ledgers on public servers).
* No release is tagged yet, so the action needs `cli-path`.

## Roadmap

The Wave issues in each repository are the roadmap: exact lookback for read-only entries, S3/GCS
data lakes, readable event and state diffs, mismatch classification, parallel replay, caching, an
HTML report, and a protocol 31 host once published.
