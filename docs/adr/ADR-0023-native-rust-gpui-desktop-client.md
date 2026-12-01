# ADR-0023: Native Rust GPUI Desktop Client
**Purpose:** Record the owner-approved migration to the native Rust GPUI desktop client.

**Last updated:** 2026-12-01

**Status:** Accepted

**Date:** 2026-11-29

**Supersedes:** ADR-0001, ADR-0002

## Context

Vityo needs a desktop workbench whose editor, Flow projection, workspace transactions, execution services, language service, and Agent collaboration share the same source-authoritative state without a fragile cross-language UI bridge. The retired Flutter client required a custom editor engine, a separate native bridge, and a daemon-oriented composition that no longer matched the desired desktop architecture.

Zed's GPUI framework provides a native Rust UI runtime with a single main process, deterministic entity state, platform input-method integration, GPU-accelerated rendering, native menus and keybindings, and direct access to Rust workspace, process, PTY, persistence, and protocol code. Vityo targets desktop operation on macOS, Linux, and Windows; mobile and web are not active production targets for this client.

## Decision

Vityo's production desktop client is a native Rust GPUI application in `products/vityo_app`.

The application uses the pinned Zed-compatible crates `gpui-pre = 0.3.14` and `gpui-pre-platform = 0.3.14` through the workspace aliases `gpui` and `gpui_platform`.

The client follows a single-main-process architecture:

- in-process crates own platform-neutral state and services:
  - `vityo-kernel` for durable workspace state
  - `vityo-workspace` for filesystem and revisioned workspace operations
  - `vityo-runtime` for process and PTY execution
  - `vityo-agent-host` for ACP hosting primitives
  - `vityo-core` for product service orchestration
- presentation crates own GPUI composition:
  - `vityo-theme`
  - `vityo-ui`
  - `vityo-editor`
  - `vityo-flow`
  - `vityo-workbench`
  - `vityo-app`
- isolation-sensitive work runs in on-demand child processes:
  - `vityo-coding-agent` for Agent protocol and provider operation
  - `styio_lspd` for language service
  - `pafio` and `styio` for execution and compilation
  - PTY shells requested through authorized Agent operations

The desktop client must not depend on the `vityo_coding_agent` crate. It discovers and launches the `vityo-coding-agent` executable as an independent child process. The normative wire schema remains `packages/vityo_agent_protocol/schema/acp-v1.schema.json`.

The handwritten prototype was initially expected to remain an independent repository asset. That portion of this decision is superseded by the owner decision dated 2026-12-01: the prototype is retired from this repository and archived externally as an independent project.

The retired Flutter frontend and Dart-only client packages are archived outside the repository. Their superseded in-repository implementation is removed rather than maintained as a parallel client.

## Consequences

1. Editor input, IME composition, selection, clipboard, menus, keybindings, rendering, and windowing use native GPUI capabilities directly.
2. Workspace state, undo/redo, execution, diagnostics, Flow projection, Agent permissions, and change review share typed Rust state rather than crossing a Flutter FFI or daemon boundary.
3. Product-boundary gates must enforce crate layering and executable-only isolation of the Coding Agent.
4. Packaging is desktop-specific. The macOS artifact is `Vityo.app`; Linux and Windows package metadata track the same Rust binaries.
5. Flutter-specific bootstrap, test, packaging, and dependency governance no longer applies to the active desktop client.
6. Historical ADR-0001 and ADR-0002 remain as provenance but do not describe the active implementation.
