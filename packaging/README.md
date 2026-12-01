# Vityo desktop packaging

`release-versions.json` versions the Vityo core and each desktop adapter
independently. The current production client is the single-main-process Rust/GPUI
`vityo` executable; `vityo-coding-agent` is bundled as an independent on-demand
child process. There is no packaged `vityod` daemon.

| Platform | Current state | Package contract |
|---|---|---|
| macOS | Implemented locally | `packaging/macos/build-app-bundle.sh` builds and ad-hoc signs `Vityo.app` |
| Linux | Contract declared; build/install automation pending | `packaging/linux/nightly.json` |
| Windows | Contract declared; build automation pending | `packaging/windows/nightly.json` |

The platform manifests stage the client, the independent Coding Agent, optional
pinned `pafio`, and Rust third-party notices. Signing is not configured for
formal distribution on any platform, so automatic updates remain disabled and
Nightly artifacts are manual-trust evidence only.

`packaging/vityo/desktop-delivery.json` is the cross-platform delivery contract:
direct user launch of the desktop client, independent child-process discovery
for the Coding Agent/language/toolchain executables, no privileged service, and
retention of user state across upgrade or uninstall.
