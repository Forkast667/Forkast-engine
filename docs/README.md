# Forkast

Forkast replays a Soroban contract's real transactions under another protocol version or other
network settings and reports what would change: success or failure, return values, events, ledger
writes, CPU, memory and resource fees.

It is read-only. It never signs or submits a transaction and needs no keys.

## Why it exists

Every Stellar protocol upgrade and every network settings vote can change what a contract call costs
and does. SDF's strategy lists "Release protocols fast and securely" as a pillar. Today a contract team
usually learns about a change after validators vote. Forkast answers a narrower, concrete question
before the vote: *what happens to the calls my users already made?*

## The three repositories

| Repository | What it is |
|---|---|
| [Forkast-engine](https://github.com/Forkast667/Forkast-engine) | Rust library: fetch history, rebuild pre-state, run two hosts, diff. These docs live here |
| [Forkast-cli](https://github.com/Forkast667/Forkast-cli) | `forkast` command: table, JSON and Markdown reports, `--fail-on` CI gate |
| [Forkast-action](https://github.com/Forkast667/Forkast-action) | GitHub Action: runs the CLI on pull requests, comments the report |

## Five-minute try

No network needed. With Rust 1.88 or later, clone the engine and the CLI side by side:

```sh
git clone https://github.com/Forkast667/Forkast-engine
git clone https://github.com/Forkast667/Forkast-cli
cd Forkast-cli
sh examples/offline.sh
```

This replays recorded testnet traffic of a small example contract against a 20% CPU repricing.

## What Forkast checks before it reports anything

Each transaction first runs under the protocol it really ran under (the **control run**). Its result
must match what the network recorded: the success flag, the success hash of the return value and
events, and the contract data it wrote. If it does not, the transaction is listed as `unreliable`
and left out of the diff. See [How a replay works](concepts/replay-lifecycle.md).

## Status

Version 0.1.0, not yet tagged. Protocols 29 and 30 are linked. No `soroban-env-host` for protocol 31
is published yet, so "next" means protocol 30, or today's protocol with proposed settings.
