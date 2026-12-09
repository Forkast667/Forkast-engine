# CLI

Source and full README: [Forkast-cli](https://github.com/Forkast667/Forkast-cli).

```text
forkast replay --contract C...[,C...] (--from N --to M | --last N) [options]
forkast tx <HASH>... [options]
forkast config targets
```

With `--source file`, `replay` takes the range from the bundle, so `--from`/`--to` are optional.
`--last` needs the RPC source.

| Option | Default | Meaning |
|---|---|---|
| `--source rpc\|datalake\|file` | `rpc` | Where history comes from |
| `--rpc-url` / `STELLAR_RPC_URL` | | RPC endpoint (`rpc` and `datalake`) |
| `--datalake-url` / `FORKAST_DATALAKE_URL` | | Galexie lake URL or directory |
| `--file` | | Bundle for `--source file` |
| `--target next\|29\|30` | `next` | Protocol of the target run |
| `--settings-override FILE` | | Settings changes for the target run ([format](engine-api.md#settings-override)) |
| `--max-txs` | `5000` | Selection limit |
| `--format table\|json\|markdown` | `table` | What goes to stdout |
| `--out FILE` | | Also write the JSON report |
| `--markdown-out FILE` | | Also write the Markdown report |
| `--record FILE` | | Write a bundle that replays this run offline |
| `--fail-on RULES` | | CI gate, below |

## `--fail-on`

| Rule | Broken when |
|---|---|
| `new-failure` | A call that succeeds now would fail |
| `result-change` | A return value or events differ |
| `any-change` | Anything differs, including CPU or fee |
| `fee:+20%`, `cpu:+20%`, `mem:+20%` | One call rises by more than the percentage |
| `fee:+500` (also `cpu`, `mem`) | One call rises by more than the amount (stroops for fees) |
| `unreliable:25%` | More than this share of transactions failed the control check |
| `no-replay` | Nothing passed the control check |

| Exit status | Meaning |
|---|---|
| 0 | Success |
| 1 | A `--fail-on` rule was broken |
| 2 | Usage or runtime error |

`FORKAST_LOG=forkast=debug` enables debug logging. URLs are never printed.
