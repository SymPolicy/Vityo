# Technology And Component Inventory

**Purpose:** Define the current technology stack, first-party components, external components, and dependency manifests for Vityo.

**Last updated:** 2026-12-01

## Current Technology Stack

1. Rust `1.100+` and Cargo workspaces.
2. Zed GPUI through the pinned `gpui-pre` crates.
3. Python 3 standard-library repository gates.
4. Bash and PowerShell only for platform packaging/installer glue.
5. GitHub Actions for CI.
6. SQL persistence through the Rust workspace implementation where already present.

The retired Flutter/Dart client, JavaScript prototype, Node/npm tooling, mobile runners, and `vityod` daemon are not current technology components.

## First-Party Components

| Component | Path | Role |
|---|---|---|
| Desktop workspace | `products/vityo_app/` | Rust/GPUI IDE client |
| Coding Agent | `products/vityo_coding_agent/` | Independent Rust ACP runtime |
| Agent protocol schema | `packages/vityo_agent_protocol/schema/acp-v1.schema.json` | Versioned wire contract |
| macOS packaging | `packaging/macos/` | Current local app-bundle implementation |
| Linux/Windows packaging contracts | `packaging/linux/`, `packaging/windows/` | Declared package contracts; automation pending |

## Current Governance Scripts

- `check_architecture_boundaries.py`: Rust crate layering.
- `check_product_line_boundaries.py`: product-line dependency boundary.
- `check_security_baseline.py`: security-critical implementation baseline.
- `secret-scan.py`: high-signal secret scan.
- `github-actions-pin-gate.py`: GitHub Actions SHA-pinning enforcement.
- `rust-coverage-gate.py`: Rust coverage collection/report validation.
- `vityo_rust_notices.py`: Rust third-party notice generation.
- `vityo_architecture.py`: source-backed architecture view generation.
- `vityo.py`: repository stage entrypoint.

## Dependency Manifests

- `products/vityo_app/Cargo.toml` and `Cargo.lock`
- `products/vityo_coding_agent/Cargo.toml` and `Cargo.lock`
- `products/vityo_app/deny.toml`
- `products/vityo_coding_agent/deny.toml`
- `toolchain/licenses/about.toml` and `toolchain/licenses/third-party-notices.txt.hbs`

Update this document whenever a language, runtime, package manager, first-party component, external component, dependency manifest, gate, or workflow boundary is added, removed, renamed, or retired.
