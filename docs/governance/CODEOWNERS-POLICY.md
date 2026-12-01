# CODEOWNERS Policy

**Purpose:** Define review ownership for the current Rust/GPUI repository layout.

**Last updated:** 2026-12-01

| Path | Owner role | Responsibility |
|------|------------|----------------|
| `products/vityo_app/crates/vityo-app/` | shell-owner | Executable composition |
| `products/vityo_app/crates/vityo-workbench/` | shell-owner | Workbench surfaces and review presentation |
| `products/vityo_app/crates/vityo-editor/` | editor-owner | Editor behavior |
| `products/vityo_app/crates/vityo-flow/` | editor-owner | Flow projection and canvas |
| `products/vityo_app/crates/vityo-kernel/` | workspace-owner | Durable state and revisions |
| `products/vityo_app/crates/vityo-workspace/` | workspace-owner | Filesystem, index, search, transactions |
| `products/vityo_app/crates/vityo-runtime/` | runtime-owner | Process and PTY management |
| `products/vityo_app/crates/vityo-agent-host/` | agent-owner | Host-side Agent process and permission transport |
| `products/vityo_app/crates/vityo-core/` | adapter-owner | Configuration and external-service orchestration |
| `products/vityo_coding_agent/` | agent-owner | Independent Coding Agent runtime |
| `packages/vityo_agent_protocol/` | agent-owner | Versioned wire schema |
| `docs/` | docs-owner | Documentation |
| `scripts/` | docs-owner | Tooling and gates |
| `toolchain/` | docs-owner | Toolchain manifests |
| `packaging/` | release-owner | Packaging contracts and platform lanes |
| `.github/workflows/` | ci-owner | CI workflows |
