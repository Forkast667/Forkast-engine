# Security policy

## Reporting a vulnerability

Please report vulnerabilities privately through GitHub's "Report a vulnerability"
button on this repository's Security tab. Do not open a public issue.
Include the version, the steps to reproduce and the impact you expect.

## Scope notes

- Forkast is read-only. It never signs or submits transactions and needs no secret key.
- RPC and data lake URLs can carry API keys. Pass them through environment
  variables or secrets. Any path that prints or stores one is a security bug.
- Ledger data, contract return values and error text are untrusted input.
- A report is evidence, not proof. Transactions that fail the control check are
  excluded, and approximated ledger entries are listed.
- Forkast has not been audited. Do not rely on a report as the only evidence for a
  protocol or settings vote.
