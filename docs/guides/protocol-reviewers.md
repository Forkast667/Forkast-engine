# Protocol and settings reviewers

For SDF engineers, validators and auditors who want evidence before a vote.

## Questions Forkast answers

* Which real calls of a contract would fail under a proposed `ConfigUpgradeSet`?
* How much would their resource fees change?
* Does a new host version change return values, events or ledger writes of real calls?

## How to read a report

* Only `calls` passed the control check. `unreliable` lists the rest with a reason. A high unreliable
  share means the pre-state could not be rebuilt, not that the upgrade is risky.
* `approximated` on a call lists entries guessed from current state. Treat those calls with care.
* `ignored_checks` lists network rules that the control run broke for a transaction the network
  accepted. They show where today's settings differ from the settings in force at the time.
* Fees are computed from measured usage and the settings in force for each run. They compare runs;
  they are not the fee charged on chain (inclusion fees and refunds are not modelled).

## Comparing hosts

`forkast config targets` lists the linked hosts. A transaction always runs its control under the
host of its own ledger's protocol. With protocol 29 history, `--target 30` compares the two hosts on
the same inputs. When a protocol 31 host is published it is added as `host_v31`
(see [Setup and architecture](../developer/setup.md)).
