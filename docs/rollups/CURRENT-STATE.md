# Current State

**Purpose:** Compact entry point for Vityo's current product identity, implementation architecture, governance, and ecosystem-owner boundaries.

**Last updated:** 2026-12-01

## Summary

1. **Vityo is the agent-native desktop IDE for Styio.** The production client is a native Rust/GPUI application for macOS, Linux, and Windows.
2. `products/vityo_app/` is a single-main-process Rust workspace. It owns workspace revisions, source editing, Flow projection, diagnostics presentation, execution orchestration, permission presentation, change review, and UI state.
3. Isolation-sensitive capabilities run as independent child processes: `vityo-coding-agent`, `styio_lspd`, `pafio`, `styio`, and explicitly authorized PTY shells. There is no separate `vityod` daemon in the current architecture.
4. `products/vityo_app` does not depend on the `vityo_coding_agent` crate. It discovers and launches the `vityo-coding-agent` executable and uses the versioned schema in `packages/vityo_agent_protocol/schema/acp-v1.schema.json`.
5. Vityo does not own compiler, package, registry, provider, model, or Agent-loop truth. Styio owns language/compiler facts; Pafio owns project/workflow facts; the Coding Agent owns provider access, tool policy, ReAct execution, and Agent sessions.
6. Local project facts come from `pafio metadata --json`; compiler identity and capability come from `styio --machine-info=json`; language semantics use `styio_lspd` when configured or discoverable.
7. Editing, workspace search, local execution, diagnostics presentation, and Flow projection remain available without an Agent. Missing external capabilities must surface as blocked or degraded states rather than guessed success.
8. The retired Flutter/Dart client, handwritten JavaScript prototype, mobile/platform runner tooling, and `vityod` daemon implementation are not active repository assets. Historical design material is under `docs/history/flutter-vityod-era/`.
9. Current release implementation is macOS-first: `packaging/macos/build-app-bundle.sh` builds the app bundle. Linux and Windows package contracts exist, but their Rust build/install automation remains a gap.
10. Active repository verification is the Rust/workspace gate set documented in [../BUILD-AND-DEV-ENV.md](../BUILD-AND-DEV-ENV.md) and wired by `.github/workflows/verify.yml`.

## Read Order

1. [../design/Vityo-Product-Spec.md](../design/Vityo-Product-Spec.md)
2. [../design/Vityo-System-Architecture.md](../design/Vityo-System-Architecture.md)
3. [../design/Vityo-Implementation-Gaps.md](../design/Vityo-Implementation-Gaps.md)
4. [../governance/SECURITY-AND-SUPPLY-CHAIN.md](../governance/SECURITY-AND-SUPPLY-CHAIN.md)
5. [../governance/RELEASE-CHECKLIST.md](../governance/RELEASE-CHECKLIST.md)

## Recovery Baseline

```bash
python3 scripts/docs-index.py --write
python3 scripts/docs-lifecycle.py validate
python3 scripts/docs-audit.py
python3 scripts/vityo.py architecture
```
