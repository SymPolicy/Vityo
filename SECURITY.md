# Vityo Security Policy

**Purpose:** Public security entry point for the current Rust/GPUI Vityo desktop client.

**Last updated:** 2026-12-01

## Supported Branch

Security fixes are handled on the active `nightly` integration line unless maintainers explicitly name a release branch.

## Reporting A Vulnerability

Do not open a public issue containing secrets, exploit steps, or live credentials. Report privately to the maintainers through the repository owner channel and include the affected surface, reproduction steps with placeholders, impact, and whether the issue involves credential storage, process execution, path escape, Agent permissions, dependency provenance, transport security, or release artifacts.

## Security Rules For Contributors

1. Never commit raw API keys, tokens, passwords, private keys, or provider credentials.
2. Store credential references in configuration; secret values belong only in the operating-system keyring or a user-approved secret store.
3. Redact secrets and user-specific paths before logs, diagnostics, screenshots, receipts, and Agent context are displayed or published.
4. Route child-process execution through the owning Rust runtime/service boundary; never concatenate untrusted input into shell commands.
5. Treat Agent requests, workspace edits, external tool output, and package metadata as untrusted input until validated.
6. Preserve revision binding, path containment, permission revocation, bounded output, cancellation, and fail-closed behavior in security-sensitive changes.

## Required Local Gates

```bash
python3 scripts/check_security_baseline.py
python3 scripts/secret-scan.py
```

The detailed security and supply-chain policy lives in [docs/governance/SECURITY-AND-SUPPLY-CHAIN.md](docs/governance/SECURITY-AND-SUPPLY-CHAIN.md).
