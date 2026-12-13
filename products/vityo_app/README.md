# Vityo Desktop Client

This directory contains the production Vityo desktop client: a native Rust GPUI application.

The editor recognizes `.io` and `.styio` as Styio source files. Opening a
file uses its exact path. Both files can appear in the workspace; resolving
an import by module name and reporting ambiguity are the compiler's job.

## Requirements

- Rust 1.100 or newer
- macOS 13+, Linux, or Windows desktop platform dependencies required by GPUI
- Optional external executables for full production behavior: `pafio`, `styio`, `styio_lspd`, and `vityo-coding-agent`

## Crate Layout

| Crate | Ownership |
|---|---|
| `vityo-kernel` | Durable workspace state, revisions, receipts, and recovery primitives |
| `vityo-workspace` | Scoped filesystem operations, indexing, search, transactions, and watch support |
| `vityo-runtime` | Managed child processes, output streams, cancellation, and PTYs |
| `vityo-agent-host` | ACP host protocol primitives and process/session operations |
| `vityo-core` | Product service orchestration: config, workspace, toolchain, LSP, Agent bridge, lexer, Flow projection |
| `vityo-theme` | Dark/light design tokens and contrast-tested palette |
| `vityo-ui` | Buttons, badges, segmented controls, split handles, and native text input |
| `vityo-editor` | GPUI multi-line source editor, tabs, diagnostics, caret, selection, undo/redo |
| `vityo-flow` | GPU canvas Flow board, nodes, cables, source dock, run strip |
| `vityo-workbench` | Complete workbench shell and service wiring |
| `vityo-app` | Executable entry point, fonts, keybindings, native menus, window setup |

Pure backend crates must not depend on GPUI or presentation crates. `vityo-app` must not depend on the `vityo_coding_agent` crate; the Agent is launched as an independent executable.

## Build, Test, Run

```bash
cargo test --manifest-path products/vityo_app/Cargo.toml --workspace
cargo clippy --manifest-path products/vityo_app/Cargo.toml --workspace --all-targets -- -D warnings
cargo fmt --manifest-path products/vityo_app/Cargo.toml --all -- --check
cargo build --manifest-path products/vityo_app/Cargo.toml --bin vityo
cargo run --manifest-path products/vityo_app/Cargo.toml --bin vityo
```

When no workspace is configured, the application opens an honestly badged demo buffer. Set `VITYO_WORKSPACE` or choose a workspace in Settings to open a real workspace. Runtime-persisted workspace selection takes precedence over the environment variable.

## macOS App Bundle

```bash
./packaging/macos/build-app-bundle.sh
open products/vityo_app/target/release/Vityo.app
```

The bundle contains `Contents/MacOS/vityo` and `Contents/Helpers/vityo-coding-agent`. The builder creates `Contents/Resources/Vityo.icns` from `assets/icons/vityo_512.png` when `sips` and `iconutil` are available, then ad-hoc signs the bundle on macOS.

## Prototype Boundary

`prototype/` at the repository root is a permanent independent asset. It is not part of this Rust production client and must not be removed or repurposed by desktop migration work.
