# Contributing

Each repository lists its Wave issues in `docs/wave-issues.md`, and `scripts/create-issues.sh` turns
them into GitHub issues. Comment on an issue before starting and put `Closes #<issue>` in the pull
request.

| Repository | Checks |
|---|---|
| Forkast-engine | `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` |
| Forkast-cli | the same, with Forkast-engine cloned next to it |
| Forkast-action | `npm ci && npm run lint && npm run typecheck && npm test` |

Rules: Conventional Commits; keep Forkast read-only; never put an RPC or data lake URL in an error or
log; network parameters come from `ConfigSettingEntry`, never constants; update README and CHANGELOG
when behaviour changes.
