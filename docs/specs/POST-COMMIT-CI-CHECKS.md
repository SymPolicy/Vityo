# Verification And CI

**Purpose:** Define the canonical local verification flow and CI evidence boundary for the current Rust/GPUI repository.

**Last updated:** 2026-12-01

## Local Verification

Run focused checks while iterating. After all scoped fixes are complete, run the relevant final verification once:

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
```

## CI Boundary

`.github/workflows/verify.yml` is the active required CI workflow. It verifies Rust formatting, linting, tests, cargo-deny policy, architecture, product-line, security, secret-scanning, and GitHub Actions pinning. It uses read-only repository permissions and does not publish artifacts.

CI success is deterministic engineering evidence only. It does not establish platform signing, distribution, live provider conversations, real development-task acceptance, or user acceptance.
