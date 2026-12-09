# Report and bundle formats

## Report (`forkast-report/1`)

| Field | Meaning |
|---|---|
| `network_passphrase` | Network of the history |
| `target` | `protocol`, `host_version`, optional `settings_label` |
| `ledgers` | `from`, `to` |
| `summary` | `selected`, `replayed`, `unreliable`, `changed`, `new_failures`, `fixed_failures`, `result_changes`, `fee_increases`, `max_fee_delta_percent`, `max_fee_delta`, `total_fee`, `total_cpu`, `truncated` |
| `calls[]` | One per reproduced transaction: `tx_hash`, `ledger`, `protocol`, `contract`, `function`, `changed`, and `before`/`after` pairs for `success`, `error`, `result`, `events`, `cpu`, `mem`, `write_bytes`, `fee`; plus `events_changed`, `state_changes`, `approximated`, `ignored_checks` |
| `unreliable[]` | `tx_hash`, `ledger`, `function`, `reason`, `approximated` |

`before` is the control run, `after` the target run. Fees are in stroops. `total_fee` and
`total_cpu` cover calls that succeeded in both runs.

## Bundle (`forkast-bundle/1`)

| Field | Meaning |
|---|---|
| `network_passphrase` | Network of the ledgers |
| `ledgers` | Base64 `LedgerCloseMeta`, ascending; unrelated transactions are trimmed |
| `entries` | Base64 `LedgerEntry` with optional `live_until`, as they were when recorded, plus the network settings |

A `live_until` of 0 marks an entry that was archived when the bundle was recorded.
