# Vityo Release Checklist

**Purpose:** Define release evidence for the current Rust/GPUI desktop client.

**Last updated:** 2026-12-01

## Release Rule

A release candidate must prove the current production architecture, not retired Flutter, prototype, mobile-runner, or `vityod` evidence. The candidate must show that:

1. Vityo remains the sole user-facing product identity and the agent-native IDE for Styio.
2. The desktop artifact is the Rust/GPUI `vityo` executable or platform bundle.
3. The independent `vityo-coding-agent` executable is included or discoverable according to the platform contract.
4. Workspace revision, path containment, process execution, Agent permission, credential-reference, redaction, and supply-chain behavior have deterministic evidence.
5. The launch artifact is a production release build, not a debug, prototype, lab, or experimental build.
6. Platform packaging, signing or explicit signing gaps, install/update/uninstall behavior, rollback or recovery behavior, and release notes are recorded for every platform claimed by the release.

## Current Verification Baseline

```bash
cargo fmt --manifest-path products/vityo_app/Cargo.toml --all -- --check
cargo clippy --manifest-path products/vityo_app/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path products/vityo_app/Cargo.toml --workspace
cargo test --manifest-path products/vityo_coding_agent/Cargo.toml
python3 scripts/check_architecture_boundaries.py
python3 scripts/check_product_line_boundaries.py
python3 scripts/check_security_baseline.py
python3 scripts/secret-scan.py
python3 scripts/github-actions-pin-gate.py --mode enforce
python3 scripts/vityo_architecture.py --check
git diff --check
```

## Platform Evidence

| Platform | Required for a claimed launch |
|---|---|
| macOS | `packaging/macos/build-app-bundle.sh`, installed-launch evidence, signing status or explicit gap, uninstall/update/rollback notes |
| Linux | Rust release build, Debian package assembly, `dpkg` install, installed-launch evidence, signing status or explicit gap |
| Windows | Rust release build, ZIP/installer assembly, per-user install, installed-launch evidence, signing status or explicit gap |

Linux and Windows automation is currently a declared gap; do not claim those launches without new evidence.

## PR Evidence Checklist

Every PR should state:

1. Which current Rust crates, packaging lanes, contracts, documentation, or CI surfaces changed.
2. Whether protocol schemas, process boundaries, credential handling, permission behavior, or dependency graphs changed.
3. Which focused verification ran and which evidence remains deferred.
4. Whether any claim requires later live external acceptance rather than deterministic engineering evidence.
