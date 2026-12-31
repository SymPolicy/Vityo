# Windows Release Packaging
**Purpose:** Define Windows release packaging evidence for the current Rust/GPUI client.

**Last updated:** 2026-12-01

The Windows package contract is declared in `packaging/windows/nightly.json` for the Rust/GPUI `vityo` client and independent `vityo-coding-agent`. Windows build automation is not yet implemented by the Rust cutover.

A future Windows release claim requires: Rust release builds, ZIP assembly, per-user installation through `packaging/windows/install.ps1`, installed-candidate launch evidence, receipt evidence, and signing/update status. There is no `vityod` daemon component.
