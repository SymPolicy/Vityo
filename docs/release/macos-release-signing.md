# macOS Release Signing
**Purpose:** Define macOS signing evidence for the current Rust/GPUI client.

**Last updated:** 2026-12-01

The current macOS packaging path is `packaging/macos/build-app-bundle.sh`. It builds the Rust/GPUI `vityo` executable and the independent `vityo-coding-agent`, assembles `Vityo.app`, generates `Vityo.icns` when Apple icon tools are available, and ad-hoc signs the bundle for local launch.

Formal Developer ID signing and notarization are not configured. The signing credential interface is implemented by `scripts/vityo_macos_signing.py`; credential values must remain in the environment or approved secret storage and must never be written to the repository. Until formal signing evidence exists, macOS artifacts are manual-trust Nightly evidence and automatic updates remain disabled.

There is no `vityod` helper in the current bundle. Nested helpers are limited to the executables declared by the current package contract, currently `Contents/Helpers/vityo-coding-agent` and optionally pinned external tools such as `pafio`.
