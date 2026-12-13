# Vityo IDE Capability Matrix

**Purpose:** Describe first-party IDE behavior and the checks needed before claiming a capability.

**Last updated:** 2026-12-13

These are acceptance criteria, not a list of shipped features. Verify the behavior on the
platform in question. An unavailable integration must report its state rather than fabricate a result.

| Area | Expected behavior | How to verify |
|---|---|---|
| Editor (E1–E4) | Source text remains authoritative across rendering, selection, undo and save. | Edit a document with multibyte text, toggle its presentation, undo and compare the saved bytes. |
| Language (L1–L9) | Highlighting and language responses refer to the correct document revision. | Change the buffer while diagnostics or a rename are pending. Reject stale edits and preserve ranges. |
| Workspace (P2–P4) | Files stay within scope. Tool discovery distinguishes missing executables from invalid input. | Open two workspaces, try an out-of-scope path and check the missing-tool result separately. |
| Commands (C1–C3) | Palette and keybindings execute the same enabled command once. | Switch focus, invoke both paths and verify that disabled commands cannot mutate state. |
| Execution (R1–R4) | Each job owns its output, cancellation and final result. | Start two jobs, cancel one and confirm that the other continues with its original limits. |
| Settings (S1–S3) | Local preferences do not contain provider credentials. | Change a setting, reopen the workspace and verify both persistence and redaction. |
| Agent (A1–A5) | Context and edits respect permissions and the current revision. | Deny a request and reject a stale proposal. Neither may change the file. |
| Modules (M1–M2) | Contributions are available only within their declared capability boundaries. | Attempt an unsupported contribution and check that it remains inactive. |
| Interaction (Q1–Q4) | Keyboard navigation, focus and layout remain usable with long content. | Exercise a narrow viewport and keyboard-only navigation. Record input latency under a repeatable workload. |
| Verification (T1–T3) | Delivery claims identify the tested revision, checks and exclusions. | Compare test results with the documented scope. Report skipped checks separately. |

See [capability maturity](./Vityo-IDE-Capability-Maturity.md) and the
[interaction quality bar](./Vityo-IDE-Interaction-Quality-Bar.md) for supporting criteria.
