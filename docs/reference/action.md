# GitHub Action

Source and full README: [Forkast-action](https://github.com/Forkast667/Forkast-action).

| Input | Default | Meaning |
|---|---|---|
| `contracts` | required | Contract IDs, comma or newline separated |
| `ledgers` | `last-1000` | `last-N` or `FIRST-LAST` |
| `rpc-url` | | Stellar RPC endpoint (pass a secret) |
| `source` | `rpc` | `rpc` or `file` |
| `file` | | Bundle for `source: file` |
| `target` | `next` | `next` or a protocol number |
| `settings-override` | | JSON file with proposed network settings |
| `fail-on` | | [Rules](cli.md#fail-on) |
| `max-txs` | `5000` | Selection limit |
| `comment` | `true` | Post or update one pull request comment |
| `comment-id` | `default` | Separates comments from several steps |
| `artifact-name` | `forkast-report` | Unique per step |
| `version` | `v0.1.0` | CLI release to download, checksum verified |
| `cli-path` | | Use a local binary instead |
| `github-token` | `github.token` | Used only for the comment |

| Output | Meaning |
|---|---|
| `replayed` | Calls that passed the control check |
| `changed` | Calls that differ under the target |
| `failures` | Calls that newly fail |
| `max-fee-delta` | Largest per-call fee change in percent |
| `report-path` | JSON report on the runner |

The data lake source is not exposed by the action yet (Wave issue in the action repository).
