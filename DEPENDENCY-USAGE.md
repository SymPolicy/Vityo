# Dependency Usage Boundary

**Purpose:** Record dependency authorization boundaries for `Vityo`.

**Last updated:** 2026-12-31

`Vityo` is an Apache-2.0 Rust/GPUI desktop application with an independent Rust Coding Agent workspace. The retired Flutter/Dart production client and handwritten JavaScript prototype are archived outside the repository; Flutter, pub.dev, and prototype npm packages are not active desktop-client dependencies.

## Desktop Client Runtime Dependencies

Direct external dependencies declared by `products/vityo_app/Cargo.toml`:

| Dependency | Manifest constraint | SPDX license | Source boundary | Usage boundary | Classification |
|---|---|---|---|---|---|
| `gpui-pre` | =0.3.14 | Apache-2.0 | crates.io, imported as `gpui` | Native GPUI entity, rendering, input, window, menu, and application framework | Runtime |
| `gpui-pre-platform` | =0.3.14 with `runtime_shaders`, `font-kit` | Apache-2.0 | crates.io, imported as `gpui_platform` | GPUI platform runtime and shader-backed native desktop integration | Runtime |
| `rusqlite` | =0.41.0 with `bundled` | MIT | crates.io | Durable local workspace state storage in `vityo-kernel` | Runtime |
| `portable-pty` | ^0.9 | MIT | crates.io | Linux/macOS PTY and Windows ConPTY process transport in `vityo-runtime` | Runtime |
| `keyring` | =4.2.0, v1 API | MIT OR Apache-2.0 | crates.io | Operating-system credential storage for provider token secret references | Runtime |
| `notify` | ^8.2 | CC0-1.0 | crates.io | Workspace filesystem change notifications | Runtime |
| `serde` | ^1.0 with `derive` | MIT OR Apache-2.0 | crates.io | Typed configuration, state, protocol-adjacent, and persisted model serialization | Runtime |
| `serde_json` | ^1.0 | MIT OR Apache-2.0 | crates.io | JSON serialization for configuration, receipts, protocol payloads, and persisted state | Runtime |
| `thiserror` | ^2.0 | MIT OR Apache-2.0 | crates.io | Typed service and boundary errors | Runtime |
| `tracing` | ^0.1 | MIT | crates.io | Structured diagnostics without credential values | Runtime |
| `log` | 0.4 | MIT OR Apache-2.0 | crates.io | Warning/error stderr logging facade for platform diagnostics | Runtime |
| `uuid` | ^1.18 with `serde`, `v4` | Apache-2.0 OR MIT | crates.io | Opaque workspace, session, proposal, request, and runtime identifiers | Runtime |
| `unicode-segmentation` | ^1.13 | MIT OR Apache-2.0 | crates.io | Grapheme-aware text cursor and editing behavior | Runtime |
| `libc` | ^0.2 | MIT OR Apache-2.0 | crates.io | Unix process, PTY, and platform integration | Runtime (Unix desktop) |
| `windows-sys` | ^0.61 with explicit Win32 features | MIT OR Apache-2.0 | crates.io | Windows process, pipe, filesystem, job-object, memory, security, and threading APIs | Runtime (Windows desktop only) |

| `gpui-pre-apple` | =0.3.14 with `font-kit`, `test-support` | Apache-2.0 | crates.io, imported as `gpui_apple` | macOS text rasterization and headless Metal regression tests | Development-only |

### Desktop third-party notices

The notice generator uses per-crate license entries for these crates.io packages
in the desktop lockfile. The desktop cargo-deny policy already accepts their licenses.

| Crate | Locked version | SPDX license | Usage |
|---|---|---|---|
| `cbindgen` | 0.28.0 | MPL-2.0 | Build-time header generation for the Apple GPUI backend |
| `dwrote` | 0.11.5 | MPL-2.0 | DirectWrite bindings for Windows font support |
| `option-ext` | 0.2.0 | MPL-2.0 | Directory lookup helper used through `dirs-sys` |
| `notify` | 8.2.2 | CC0-1.0 | Workspace filesystem notifications |

## Coding Agent Runtime Dependencies

Direct external dependencies declared by `products/vityo_coding_agent/Cargo.toml` remain governed separately because the Agent is an independent executable and must not become a desktop-client crate dependency:

| Dependency | Manifest constraint | SPDX license | Usage boundary | Classification |
|---|---|---|---|---|
| `agent-client-protocol` | pinned in manifest | Apache-2.0 | ACP v1 protocol types and stdio session boundary | Runtime |
| `async-openai` | pinned in manifest | MIT | Chat request and response types only (`chat-completion-types`) | Runtime |
| `async-trait` | ^0.1 | MIT OR Apache-2.0 | Async provider, policy, host, session, and tool traits | Runtime |
| `eventsource-stream2` | =0.4.0 | MIT OR Apache-2.0 | Decode server-sent events from the configured provider via the crates.io parser | Runtime |
| `fs2` | pinned in manifest | MIT OR Apache-2.0 | Cross-process file locking for durable Agent state | Runtime |
| `futures` | ^0.3 | MIT OR Apache-2.0 | Async stream composition | Runtime |
| `keyring` | pinned in manifest | MIT OR Apache-2.0 | Native credential lookup by configured secret reference | Runtime |
| `reqwest` | pinned in manifest | MIT OR Apache-2.0 | TLS HTTP transport for configured OpenAI-compatible providers | Runtime |
| `rmcp` | =3.9.0 | Apache-2.0 | MCP client types and child-process transport library support | Runtime |
| `secrecy` | pinned in manifest | Apache-2.0 OR MIT | Secret-marked credential values | Runtime |
| `serde` | ^1.0 | MIT OR Apache-2.0 | Typed protocol, provider, session, policy, and tool serialization | Runtime |
| `serde_json` | ^1.0 | MIT OR Apache-2.0 | JSON protocol and persisted-state serialization | Runtime |
| `sha2` | ^0.10 | MIT OR Apache-2.0 | SHA-256 content digests | Runtime |
| `thiserror` | ^2.0 | MIT OR Apache-2.0 | Typed Agent boundary errors | Runtime |
| `tokio` | ^1.x | MIT | Async process, stream, task, signal, and runtime execution | Runtime |
| `tokio-util` | ^0.7 | MIT | Structured cancellation tokens | Runtime |
| `tracing` | ^0.1 | MIT | Structured credential-safe diagnostics | Runtime |
| `uuid` | ^1.x | Apache-2.0 OR MIT | Opaque Agent session, request, and effect identifiers | Runtime |
| `tempfile` | ^3 | MIT OR Apache-2.0 | Isolated deterministic test directories | Dev |

Exact constraints and resolved versions are authoritative in `products/vityo_coding_agent/Cargo.toml` and `Cargo.lock`.

## Protocol Schema Asset

`packages/vityo_agent_protocol/schema/acp-v1.schema.json` is the normative versioned wire schema shared by Vityo and compatible Agents. It is not a runtime package dependency.

## Prototype Dependencies

| Dependency | Version | SPDX license | Source boundary | Usage boundary | Classification |
|---|---|---|---|---|---|

## Build / CI / Platform Toolchain Dependencies

| Dependency | Version | Source / installation | Classification |
|---|---|---|---|
| Rust / Cargo | 1.100 or newer for `products/vityo_app` | System rustup toolchain | Build / Test |
| Xcode command-line tools | System version | macOS platform toolchain, required for native compilation and `iconutil`/`codesign` packaging support | Build / Package |
| CMake / platform build tools | System version | Required transitively by selected native dependencies on supported platforms | Build |
| Python standard library | 3.x | Repository gate scripts | CI / Scripts |
| Bash | System | Packaging and repository scripts | CI / Scripts |
| `cargo-about` | 0.9.2 | Project-local Cargo installation when notice generation is requested | License / Notices |

## UI Assets

Bundled font files are stored under `products/vityo_app/assets/fonts/plex/` and are IBM Plex Sans Condensed / IBM Plex Mono TTF assets. IBM Plex is distributed under the SIL Open Font License; before adding or replacing font files, retain the corresponding license evidence in the same asset tree and update this inventory.

The application icon source is `products/vityo_app/assets/icons/vityo_512.png`, used to generate the macOS `Vityo.icns` bundle icon.

Bundled interface icons are regular-weight Phosphor Icons SVG assets under `products/vityo_app/assets/icons/phosphor/`, embedded at compile time. Phosphor Icons are distributed under the MIT license; the upstream license text is retained at `products/vityo_app/assets/icons/phosphor/LICENSE`.

## Local Agent Infrastructure Integration

`Vityo` integrates with the open-source Virtual-Agent infrastructure installed on the operator's machine. This is an external local service boundary, not a crate dependency: no Virtual-Agent code is vendored or linked.

| Integration surface | Source boundary | Usage boundary | Classification |
|---|---|---|---|
| Virtual-Agent (`va`) binary discovery | Public open-source project, installed operator-side | Optional runtime detection of `va` on `PATH` for agent catalog availability | Runtime (optional, operator-provided) |
| Virtual-Agent registry document | Operator-local `registry.json` read-only inspection | Read-only catalog enumeration of operator-registered agents, providers, models, and effort profiles; no writes cross this boundary | Runtime (optional, operator-local data) |
| `va serve` session relay | `a4aa.v1` NDJSON/JSON-RPC stdio protocol | Chat session open/prompt/event frames through the relay's public protocol | Runtime (optional) |

The desktop client degrades gracefully when Virtual-Agent is absent; no operator registry contents, agent names, or model identifiers are embedded in the repository — test fixtures use synthetic placeholder data only.

## Policy Rules

1. **No commercial/paid/proprietary dependencies.** No dependency may require commercial authorization, paid licensing, subscription access, membership access, trial-only terms, proprietary-use approval, or private registry access.
2. **Pre-registration required.** Any future direct dependency must be listed here with SPDX license evidence, source boundary, and usage boundary before audit.
3. **Retired assets stay external.** Dependencies belonging to the archived Flutter client or handwritten prototype must not be reintroduced as product runtime, development, or CI requirements.
4. **Process isolation.** `vityo-coding-agent` remains an independent executable. Adding it as a Cargo dependency of `products/vityo_app` violates the product boundary regardless of license.
5. **License evidence required.** Each dependency must carry a recognized SPDX license identifier or explicit license evidence.
6. **Gate enforcement.** Dependency, architecture, product-line, security, privacy, and supply-chain gates evaluate the maintained Rust manifests rather than retired Flutter/Dart or prototype manifests.
