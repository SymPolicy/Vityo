# Vityo Product Definition

Vityo is the Styio Agent-native desktop IDE. Its production client is a native Rust application built with Zed's GPUI framework. The supported client platforms are macOS, Linux, and Windows.

## Product Surfaces

- **Source editor**: native multi-line editing, IME input, selection, clipboard, undo/redo, tabs, diagnostics, save revision validation, and syntax-aware Styio/TOML display.
- **Flow workbench**: source-authoritative pipeline/function projection, draggable node layout, animated execution cables, source dock, pan/zoom canvas, and live re-projection from edited source.
- **Workspace explorer**: recursive lazy directory tree, file tabs, external-change refresh, fuzzy quick open, and revision-preserving multi-file editing.
- **Execution services**: honest toolchain discovery, `pafio run/test` execution, cancellation, streamed output, execution receipts, and degraded-state explanations.
- **Language service**: optional `styio_lspd` child process with didOpen/didChange/didSave, diagnostics, and document symbols; local parsing remains an explicit degraded projection.
- **Agent workbench**: independent `vityo-coding-agent` child process over ACP, permission cards, workspace-change proposals, diff review, prompt composer, and honest unconfigured/demo states.
- **Settings**: non-blocking side drawer for appearance, workspace, model/provider configuration, Agent connection, language service, execution service, and product information.

## Process Boundary

The desktop client is a single-main-process Rust executable named `vityo`. In-process crates own deterministic workspace and UI state. Isolation-sensitive capabilities run as child processes:

- `vityo-coding-agent` for Agent/provider operation
- `styio_lspd` for language semantics
- `pafio` and `styio` for project execution and compilation
- explicitly authorized PTY shells

`products/vityo_app` must not depend on the `vityo_coding_agent` Cargo crate. It discovers the `vityo-coding-agent` executable and communicates through the versioned Agent protocol. The normative schema is `packages/vityo_agent_protocol/schema/acp-v1.schema.json`.

## Build And Package

```bash
cargo test --manifest-path products/vityo_app/Cargo.toml --workspace
cargo build --manifest-path products/vityo_app/Cargo.toml --bin vityo
./packaging/macos/build-app-bundle.sh
```

The macOS packaging command builds both `vityo` and `vityo-coding-agent`, assembles `products/vityo_app/target/release/Vityo.app`, generates `Vityo.icns` when Apple icon tools are available, and ad-hoc signs the bundle for local launch.

## Retired Prototype

The handwritten JavaScript prototype is retired from this repository by owner decision and archived outside the repository as an independent project. It is not the production client and must not be restored as an in-repository asset.
