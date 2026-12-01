# Vityo Linux Packaging

**Purpose:** Define the Linux Nightly Debian package contract for the Rust/GPUI desktop client.

## Directory Layout

```
packaging/linux/
├── io.vityo.desktop       # FreeDesktop.org Desktop Entry
├── io.vityo.metainfo.xml  # AppStream metadata
├── nightly.json           # Package inputs, signing and update policy
├── DEBIAN/control         # Debian/Ubuntu package metadata
└── README.md              # This file
```

## Current Build State

The Linux package contract is declared in `nightly.json`, but Linux build and
install automation is not yet implemented by the Rust cutover. The manifest
stages the `vityo` client, the independent `vityo-coding-agent`, optional pinned
`pafio`, and Rust third-party notices. There is no `vityod` daemon component.

Repository signing is not configured. Therefore Linux automatic updates remain
disabled and any future Nightly package is manual-trust evidence only.
