# Vityo System Architecture

**Purpose:** Source-backed system architecture for the current Rust/GPUI desktop client and its independent child-process boundaries.

**Last updated:** 2026-12-01

## Architecture Contract

1. `products/vityo_app/` is the single-main-process Rust GPUI desktop client.
2. `vityo-kernel` owns durable workspace state and revision facts.
3. `vityo-workspace` owns bounded filesystem, indexing, search, watcher, and transaction services.
4. `vityo-runtime` owns managed processes, output streams, deadlines, cancellation, and PTY behavior.
5. `vityo-agent-host` owns host-side ACP process, correlation, permission, and proposal primitives.
6. `vityo-core` owns configuration and service orchestration without depending on presentation crates.
7. `vityo-theme` and `vityo-ui` own design tokens and primitive UI behavior.
8. `vityo-editor`, `vityo-flow`, `vityo-workbench`, and `vityo-app` own the editor, Flow canvas, workbench composition, and executable entrypoint.
9. `vityo-coding-agent` is an independent executable, not a Cargo dependency of the desktop workspace.
10. `styio_lspd`, `pafio`, `styio`, and authorized PTY shells are external child-process capabilities. Missing capabilities produce explicit degraded or blocked states.
11. The retired Flutter client, prototype, mobile runners, and `vityod` daemon are not current architecture nodes.

<!-- VITYO_ARCHITECTURE:START -->
Generated from [`system-architecture.json`](./architecture-views/system-architecture.json).

```mermaid
flowchart LR
  subgraph client["Desktop client"]
    direction TB
    app["vityo app shell · CURRENT"]
    workbench["workbench · CURRENT"]
    editor_flow["editor + flow · CURRENT"]
  end
  subgraph workspace["Workspace truth"]
    direction TB
    kernel["vityo-kernel · CURRENT"]
    workspace_service["vityo-workspace · CURRENT"]
  end
  subgraph runtime["Runtime host"]
    direction TB
    process_runtime["vityo-runtime · CURRENT"]
    agent_host["vityo-agent-host · CURRENT"]
    core["vityo-core · CURRENT"]
  end
  subgraph external["External capabilities"]
    direction TB
    coding_agent["vityo-coding-agent · CURRENT"]
    language_toolchain["Styio/Pafio toolchain · CURRENT"]
    pty["authorized PTY shells · CURRENT"]
  end
  subgraph contracts["Contracts"]
    direction TB
    acp["ACP v1 schema · CURRENT"]
  end
  app -->|"compose shell"| workbench
  workbench -->|"open and project source"| editor_flow
  workbench -->|"read and commit revisions"| kernel
  kernel -->|"durable workspace transactions"| workspace_service
  workbench -->|"review prompts permissions proposals"| agent_host
  agent_host -->|"supervised ACP stdio"| coding_agent
  agent_host -->|"validate wire contract"| acp
  core -->|"discover and launch"| language_toolchain
  core -->|"orchestrate execution"| process_runtime
  process_runtime -->|"bounded authorized execution"| pty
  language_toolchain -->|"diagnostics and symbols"| editor_flow
```
<!-- VITYO_ARCHITECTURE:END -->

## Verification Boundary

The architecture view is generated from [`architecture-views/system-architecture.json`](./architecture-views/system-architecture.json) by `scripts/vityo_architecture.py`. Rust crate layering is independently enforced by `scripts/check_architecture_boundaries.py`; product-line dependency boundaries are enforced by `scripts/check_product_line_boundaries.py`.
