# How a replay works

## Steps

1. **Select.** Scan the ledger range (or the ledgers holding the given transaction hashes) and keep
   `InvokeHostFunction` transactions that invoke one of the contracts, or whose footprint uses its data.
   Selection stops at `max_txs` (default 5000) and the report says `truncated`.
2. **Record writes.** Scan the same ledgers again and record every change to a footprint key (and its
   TTL key) in apply order: fee charges, the transaction's own changes, then fee refunds.
3. **Rebuild pre-state.** For each footprint key, take the value just before the transaction:
   * written in the scanned ledgers: the exact value from ledger metadata;
   * not written since: the current value (its `lastModifiedLedgerSeq` is older than the ledger);
   * written only after the transaction: the current value, listed in `approximated`.
4. **Control run** under the protocol of the ledger, with network settings from the source.
5. **Target run** under the target protocol, with the settings override applied.
6. **Diff** and summarise.

## Transaction states

```mermaid
stateDiagram-v2
  [*] --> Selected
  Selected --> Unreliable: no host for its protocol
  Selected --> ControlRun
  ControlRun --> Unreliable: success, result, events or writes differ from the chain
  ControlRun --> TargetRun: reproduced
  TargetRun --> Unchanged
  TargetRun --> Changed
  Changed --> NewFailure: failed only under the target
```

## The control check

| On chain | Control run | Outcome |
|---|---|---|
| Failed | Failed | Reproduced, diffed |
| Failed | Succeeded | `unreliable` |
| Succeeded | Failed | `unreliable` |
| Succeeded | Succeeded, same success hash and contract data writes | Reproduced, diffed |
| Succeeded | Succeeded, different hash or writes | `unreliable` |

The success hash is the SHA-256 of `InvokeHostFunctionSuccessPreImage` (return value and events),
the value stellar-core stores in the transaction result.

When a transaction the network accepted breaks a network rule in the control run (for example the
declared resource fee is below today's minimum), that rule says something about the settings Forkast
had, not about the target. Such rules are dropped from both runs and listed in `ignored_checks`.

## TTLs and archived entries

An entry's TTL before the transaction comes from ledger metadata when it was written in the scanned
range, otherwise from current state. Stellar RPC reports archived entries with
`liveUntilLedgerSeq` 0; that value says nothing about the past, so Forkast treats the TTL as unknown,
assumes the entry was live, and lists it in `approximated`. Entries restored by the transaction
itself (`archived_soroban_entries`) get the minimum persistent TTL from the restore.
