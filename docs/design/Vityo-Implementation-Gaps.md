# Vityo Implementation Gaps

**Purpose:** Register active gaps in the current Rust/GPUI implementation. Retired Flutter/vityod gaps are preserved only as history and do not count as current product gaps.

**Last updated:** 2026-12-01

## Active Gaps

| Gap | Status | Owner | Required closure |
|---|---|---|---|
| Linux packaging automation | Declared contract, not implemented | Vityo release | Build the Rust client and Coding Agent, assemble the Debian package, install it, launch the installed candidate, and capture receipt evidence. |
| Windows packaging automation | Declared contract, not implemented | Vityo release | Build the Rust client and Coding Agent, assemble the ZIP/installer lane, install per-user, launch the installed candidate, and capture receipt evidence. |
| Formal signing and notarization | Explicit gap | Vityo release | Configure platform signing credentials and produce signed/notarized distribution evidence; until then automatic updates remain disabled. |
| Linux and Windows runtime validation | Incomplete | Vityo | Run the current Rust workspace tests and packaged-candidate smoke evidence on matching Linux and Windows hosts. |
| Live Agent acceptance | Separate workflow | Designated acceptance agent | Run real provider conversations and real development tasks only after local engineering evidence passes; implementation work does not use live acceptance as a substitute for deterministic tests. |
| External toolchain matrix | Partially local | Vityo + Styio/Pafio owners | Validate pinned `pafio`, `styio`, and `styio_lspd` combinations against the current Rust child-process routes. |

## Closure Rule

A gap closes only when the current Rust/GPUI implementation has deterministic engineering evidence and, where applicable, packaged-candidate evidence. Do not reuse retired Flutter test evidence or `vityod` packaging evidence as proof for the current client.
