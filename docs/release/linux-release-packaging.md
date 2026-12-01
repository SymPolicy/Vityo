# Linux Release Packaging
**Purpose:** Define Linux release packaging evidence for the current Rust/GPUI client.

**Last updated:** 2026-12-01

The Linux package contract is declared in `packaging/linux/nightly.json` for the Rust/GPUI `vityo` client and independent `vityo-coding-agent`. Linux build and install automation is not yet implemented by the Rust cutover.

A future Linux release claim requires: Rust release builds, Debian package assembly, `dpkg` installation, installed-candidate launch evidence, receipt evidence, and signing/update status. There is no `vityod` daemon component.
