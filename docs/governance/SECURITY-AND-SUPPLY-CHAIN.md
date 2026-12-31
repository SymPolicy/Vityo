# Security And Supply Chain Policy

**Purpose:** Define the current security, credential, process-execution, dependency, CI, and release-artifact boundaries for the Rust/GPUI Vityo repository.

**Last updated:** 2026-12-01

## 1. Product Security Boundary

The production client is the single-main-process Rust/GPUI `vityo` application. In-process crates own deterministic workspace and UI state. Isolation-sensitive capabilities run as independent child processes: `vityo-coding-agent`, `styio_lspd`, `pafio`, `styio`, and explicitly authorized PTY shells. There is no `vityod` daemon.

Security-sensitive implementation ownership is therefore in the current Rust crates:

- `vityo-kernel`: durable workspace state, revision ordering, atomic transactions, recovery journals
- `vityo-workspace`: path containment, filesystem effects, search/index bounds, symlink and traversal rejection
- `vityo-runtime`: process lifetime, output bounds, cancellation, deadlines, PTY behavior
- `vityo-agent-host`: ACP transport, correlation, permission offers, revocation, redacted responses
- `vityo-core`: provider references, toolchain discovery, service configuration, degraded states
- `vityo-workbench`: user-visible permission, proposal, diff, and workspace-review presentation

## 2. Credential Handling

1. API tokens and passwords must never be committed or written into provider configuration.
2. Configuration may contain opaque secret references; secret values belong in the operating-system keyring or an explicitly approved secret store.
3. Logs, diagnostics, receipts, screenshots, Agent context, and test fixtures must redact credential-shaped values and user-specific paths.
4. A missing credential must produce an explicit unconfigured or blocked state; it must not trigger insecure fallback or silent provider access.

## 3. Process And Workspace Execution

1. External commands must use argv-based execution through the owning Rust service boundary; untrusted input must not be concatenated into shell commands.
2. Workspace writes must be revision-bound, path-contained, atomic through the owning transaction path, and must reject symlink or traversal escape before effects occur.
3. Process output must be bounded; cancellation and process termination must be represented honestly.
4. Agent-driven edits remain proposals until the IDE-authorized review/commit path accepts them.
5. Revocation must prevent later effects, not merely hide their presentation.

## 4. Dependency Provenance

Dependabot covers GitHub Actions and the two Rust manifest directories: `/products/vityo_app` and `/products/vityo_coding_agent`.

Rust dependency policy is enforced through `cargo-deny`, `products/vityo_app/deny.toml`, and `products/vityo_coding_agent/deny.toml`:

- unknown registries and unknown git sources are denied
- yanked crates are denied
- wildcard dependencies are denied
- copyleft and non-permissive licenses listed as denied must not ship
- direct dependency additions must also update `DEPENDENCY-USAGE.md` with license, source, and usage-boundary evidence

Python repository scripts should use the standard library unless a pinned third-party dependency is explicitly justified.

## 5. CI Authority

`.github/workflows/verify.yml` is the active CI workflow. It uses read-only repository permissions and SHA-pinned actions. It must not publish artifacts, write to the repository, or expose secrets. New privileged workflows require explicit security review.

## 6. Release Artifacts

Release artifacts must be built from the current Rust workspaces. macOS packaging stages the client and independent Coding Agent into `Vityo.app`. Linux and Windows package contracts are declared but their automation remains a release gap. No package may ship a retired Flutter runner, web prototype, or `vityod` daemon component.

Signing is currently an explicit distribution gap. Until platform signing is configured, automatic updates remain disabled and Nightly artifacts are manual-trust evidence only.

## 7. Required Local Gates

```bash
python3 scripts/check_security_baseline.py
python3 scripts/secret-scan.py
python3 scripts/github-actions-pin-gate.py --mode enforce
cargo clippy --manifest-path products/vityo_app/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path products/vityo_app/Cargo.toml --workspace
```

## 8. Incident Response

If a dependency has a known vulnerability: identify the affected locked graph, upgrade only to a version confirmed safer and compatible, update `DEPENDENCY-USAGE.md` and notices, run focused verification, and document remaining exposure honestly. If credential material is committed, rotate it before publication continues and treat the committed value as compromised.
