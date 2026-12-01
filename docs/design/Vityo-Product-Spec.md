# Vityo Product Spec

**Purpose:** Current product specification for the Rust/GPUI Vityo desktop IDE.

**Last updated:** 2026-12-01

## Product Identity

Vityo is the Styio Agent-native desktop IDE. It unifies source editing, authoritative language/toolchain facts, execution evidence, Flow projection, and reviewable Agent collaboration in one trusted desktop workbench.

## Current Product Surfaces

1. **Source editor**: native multi-line editing, IME input, selection, clipboard, undo/redo, tabs, diagnostics, save revision validation, and syntax-aware display.
2. **Flow workbench**: source-authoritative pipeline/function projection, draggable nodes, animated execution cables, source dock, pan/zoom canvas, and live re-projection from edited source.
3. **Workspace explorer**: recursive lazy directory tree, file tabs, external-change refresh, fuzzy quick open, and revision-preserving multi-file editing.
4. **Execution services**: honest toolchain discovery, `pafio run/test` execution, cancellation, streamed output, execution receipts, and degraded-state explanations.
5. **Language service**: optional `styio_lspd` child process with document synchronization, diagnostics, and symbols; local parsing is an explicit degraded projection.
6. **Agent workbench**: independent `vityo-coding-agent` child process over ACP, permission cards, workspace-change proposals, diff review, prompt composer, and honest unconfigured states.
7. **Settings**: non-blocking side drawer for appearance, workspace, provider/model configuration, Agent connection, language service, execution service, and product information.

## Process Boundary

The desktop client is one main Rust process. In-process crates own deterministic workspace and UI state. Isolation-sensitive capabilities run as child processes:

- `vityo-coding-agent` for provider/model and Agent-loop operation
- `styio_lspd` for language semantics
- `pafio` and `styio` for project execution and compiler facts
- explicitly authorized PTY shells

There is no separate `vityod` daemon. `products/vityo_app` must not depend on the `vityo_coding_agent` crate; it launches the executable and uses the versioned wire schema in `packages/vityo_agent_protocol/schema/acp-v1.schema.json`.

## Retired Implementation Assets

The Flutter/Dart client, handwritten JavaScript prototype, mobile runners, web runner tooling, and separate daemon implementation are retired. Their remaining design material is historical evidence only under `docs/history/flutter-vityod-era/`; it is not a current compatibility or support surface.
