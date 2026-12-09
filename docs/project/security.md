# Security

Report vulnerabilities privately through the "Report a vulnerability" button on the affected
repository's Security tab. Do not open a public issue.

* Forkast is read-only. It never signs or submits transactions and needs no secret key.
* RPC and data lake URLs can carry API keys. Pass them through environment variables or secrets;
  any path that prints or stores one is a security bug.
* Ledger data, return values and error text are untrusted input.
* A report is evidence, not proof. Forkast has not been audited.
