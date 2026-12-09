# Fees and settings: worked numbers

## What a Soroban call pays for

A Soroban transaction declares its resources (CPU instructions, disk reads, write bytes, footprint)
and pays a resource fee computed from network settings (`ConfigSettingEntry` values) voted on by
validators: a fee per instruction increment, per entry read and written, per KB read, written and
stored in history, per KB of events, per KB of transaction size, plus rent for TTL. Forkast reads
these settings from the source and never uses constants.

For each run Forkast computes the resource fee of the **measured** usage. It compares the control
run with the target run; it is not the fee the network charged (inclusion fees and refunds are not
modelled).

## Why a repricing can break calls that did not change

A transaction declares an instruction limit up front, usually from simulation plus a margin. If a
settings vote makes CPU dearer, the same code needs more metered instructions. When that exceeds the
declared limit, the call fails, even though nothing in the contract changed.

## Worked example 1: testnet example contract, CPU +20%

Recorded testnet traffic of the example counter contract (7 transactions, one of which failed on
chain), replayed with `{"cpu_cost_percent": 120}`:

| Transaction | Function | Control CPU | Target CPU | Outcome |
|---|---|---|---|---|
| 3904bdf1… | (create contract) | 594,028 | 677,145 | new failure |
| 45e3871d… | claim | 369,898 | 432,274 | new failure |
| 8bc298e1… | increment | 383,315 | 444,600 | new failure |
| a10b0a7b… | increment | 373,592 | 433,038 | new failure |
| 63c4eaca… | close | 331,991 | 388,390 | new failure |
| 363e148e… | work | 1,675,005 | 1,736,045 | still succeeds, fee 1,852 → 1,870 stroops (+1.0%) |
| 9ed2ac4a… | claim | 319,858 | 380,362 | failed on chain, still fails |

Five of six calls that succeeded would fail: their declared instruction limits had little headroom.
`work` declared enough, so it only pays 1% more.

Reproduce: `sh examples/offline.sh` in Forkast-cli.

## Worked example 2: real mainnet traffic, CPU +20%

20 consecutive mainnet ledgers (65894141 to 65894160, 2026-12-08), filtered to calls that use the
native asset contract's data: 98 calls (mostly DEX swaps), all reproduced by the control run.

| | Control | CPU +20% |
|---|---|---|
| Calls reproduced | 98 | 98 |
| New failures | | 0 |
| Total CPU instructions | 125,071,059 | 144,677,200 (+15.7%) |
| Total resource fee (stroops) | 240,024 | 245,906 (+2.5%) |
| Largest per-call fee change | | +3.9% |

Mainnet clients declared enough headroom, so nothing breaks; the cost rises by a few percent
because CPU is one fee component among several.

Reproduce (read-only, any mainnet RPC):

```sh
STELLAR_RPC_URL=<mainnet RPC URL> forkast replay \
  --contract CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA --last 20 \
  --settings-override examples/cpu-plus-20.json
```

The numbers change with the ledgers you pick; one of these ledgers is kept as the
`mainnet.bundle.json` test fixture.
