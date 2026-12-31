# Build And Development Environment

**Purpose:** Define the current host requirements and local verification path for the Rust/GPUI Vityo desktop client.

**Last updated:** 2026-12-01

## Supported Development Targets

Vityo is a native desktop application for macOS, Linux, and Windows. The retired Flutter/Dart client, mobile runners, web prototype, Android/iOS tooling, and the separate `vityod` daemon are no longer repository implementation targets.

## Required Tools

1. Rust `1.100` or newer with `rustfmt` and `clippy`.
2. Python 3 for repository gates.
3. Git.
4. On macOS, Apple command-line tools are required only for bundle/icon/signing operations.
5. Optional external executables used by the product at runtime: `pafio`, `styio`, and `styio_lspd`.

## Focused Verification

```bash
cargo fmt --manifest-path products/vityo_app/Cargo.toml --all -- --check
cargo clippy --manifest-path products/vityo_app/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path products/vityo_app/Cargo.toml --workspace
python3 scripts/check_architecture_boundaries.py
python3 scripts/check_product_line_boundaries.py
python3 scripts/check_security_baseline.py
python3 scripts/secret-scan.py
python3 scripts/github-actions-pin-gate.py --mode enforce
```

## Build And Run

```bash
cargo build --manifest-path products/vityo_app/Cargo.toml --bin vityo
cargo run --manifest-path products/vityo_app/Cargo.toml --bin vityo
```

Independent Coding Agent:

```bash
cargo test --manifest-path products/vityo_coding_agent/Cargo.toml
cargo build --release --manifest-path products/vityo_coding_agent/Cargo.toml --bin vityo-coding-agent
```

macOS bundle:

```bash
./packaging/macos/build-app-bundle.sh
open products/vityo_app/target/release/Vityo.app
```

Linux and Windows package contracts are declared under `packaging/`, but their Rust build/install automation remains a release gap.
