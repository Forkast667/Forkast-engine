# CI maintainers

## GitHub Action

```yaml
permissions:
  contents: read
  pull-requests: write
jobs:
  replay:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: Forkast667/Forkast-action@v1
        with:
          contracts: ${{ vars.CONTRACT_IDS }}
          ledgers: last-1000
          rpc-url: ${{ secrets.STELLAR_RPC_URL }}
          fail-on: "fee:+25%,new-failure,no-replay"
```

Until the first CLI release exists, build the CLI in the job and pass `cli-path`. The action's own
`end-to-end` CI job does exactly that.

## Choosing rules

* Always add `no-replay`: without it, a run that diffed nothing passes.
* `unreliable:25%` fails when too many transactions could not be reproduced.
* `new-failure` and `result-change` catch behaviour changes; `fee:+N%` catches cost changes.

Exit status 1 means a rule was broken; 2 means a usage or runtime error. The report is uploaded and
commented in both cases.

## Forks

Pull requests from forks get no secrets and a read-only token. The comment is skipped and an RPC
secret is unavailable. Do not switch to `pull_request_target` to get around it.
