# Contract teams

You run a Soroban contract and want to know what an upgrade or a settings vote does to it.

## Check recent traffic

You need a Stellar RPC endpoint for the network the contract runs on. Public servers keep about
seven days (120,960 ledgers) of history.

```sh
export STELLAR_RPC_URL=<your RPC URL>
forkast replay --contract <CONTRACT_ID> --last 1000 --target next
```

Read the summary first:

* `replayed` must be above zero. If every call is `unreliable`, the report proves nothing.
* `new failures` are calls that succeed today and would fail under the target.
* `fees` and `max fee delta` show the cost change for calls that succeed in both runs.

## Try a proposed settings change

Validators vote on network settings as a `ConfigUpgradeSet`. Put it, or a simpler change, in a JSON
file and pass it with `--settings-override`:

```json
{ "label": "CPU +20%", "cpu_cost_percent": 120 }
```

```sh
forkast replay --contract <CONTRACT_ID> --last 1000 --settings-override cpu-plus-20.json
```

A call that declared just enough instructions can fail under dearer CPU costs even though its code
did not change. The testnet example in the CLI repository shows this: 5 of its 7 recorded calls
fail under a 20% CPU repricing.

## Keep evidence

`--record bundle.json` writes the ledgers and entries the replay used. Anyone can replay the bundle
offline with `--source file --file bundle.json` and get the same report.

## Older traffic

For ledgers outside the RPC window, use a Galexie data lake (`--source datalake --datalake-url ...`).
Current entries still come from RPC. For older history, see
[Limitations](../project/limitations.md) for what a data-lake replay can and cannot rebuild.
