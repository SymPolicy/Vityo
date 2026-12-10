# Vityo Runtime Configuration

**Purpose:** Document the shared runtime configuration for the Vityo IDE and Coding Agent.

**Last updated:** 2026-12-11

Vityo uses one process-wide runtime-configuration singleton for operational
limits, capacities, polling intervals, endpoint/model defaults, and storage or
protocol resource bounds in both the native IDE and the first-party Coding
Agent. Production code reads immutable snapshots through
`vityo_runtime_config::runtime_config()`. A snapshot replacement is atomic:
readers either see the complete previous snapshot or the complete new snapshot.

The configuration file is JSON. The default path is
`~/.vityo/runtime.json`; a process may select another file with the
`VITYO_RUNTIME_CONFIG` environment variable. The variable is read when the
process singleton is first used. The workbench supplies the same absolute path
to its first-party child after clearing the inherited environment. An agent with
no explicit path or home directory uses built-in defaults, never a file relative
to the workspace.

A default-value example is maintained at
[`packages/vityo_runtime_config/runtime.example.json`](../../packages/vityo_runtime_config/runtime.example.json).

## Loading and hot reload

- A missing file or an omitted optional field falls back to the built-in
  defaults.
- Every object rejects unknown keys (`deny_unknown_fields`), so misspelled
  settings fail closed instead of being silently ignored.
- Every numeric operational value must be positive; cross-field constraints
  are validated before activation.
- At operation boundaries the service compares bounded file contents, not just
  their timestamps. Nested service calls and a suspended coding-agent turn retain
  the same snapshot. A changed file is parsed and validated as a complete document before it replaces the
  current snapshot; no process restart is required.
- A syntactically invalid, oversized, or semantically invalid file leaves the
  last valid snapshot active and emits a non-secret warning on stderr without
  echoing rejected JSON values. Deleting the file returns the process to the
  built-in defaults.
- Existing `Arc` snapshots remain valid for code already using them; later
  calls receive the newest valid snapshot.

## Secret boundary

Runtime configuration is not a credential store. Do not place tokens,
passwords, private keys, session cookies, or provider secrets in
`runtime.json`. Provider authentication remains in the existing non-secret
`provider.json` secret-reference flow resolved through the platform credential
store. Configuration examples and log output must never contain secret values.

## Configuration scope

Use this file for operator-tunable runtime policy: capacities, queue and cache
bounds, process/output retention, polling intervals, provider retry fallback,
model defaults used when creating a provider profile, workspace indexing/search limits,
and storage or protocol resource limits. It intentionally does not redefine mathematical
constants, protocol names or versions, serialization keys, enum state names,
visual design constants, allocation-size hints, lexer keywords, or test-only
deadlines.

Changing protocol resource bounds can affect interoperability with another
Vityo endpoint. Operators should keep the defaults unless both sides of a
deployment are intentionally configured together.

`ide.agentHost.pollBatchMessages` caps the number of complete queued Agent
messages returned in one poll (default: 128). Payload bytes are bounded
separately by `maximumMessageBytes` and `maximumBufferedBytes`. If a
pre-release configuration uses `pollBatchBytes`, rename that key to
`pollBatchMessages` and keep its numeric value: the old key also counted
messages and is no longer accepted.

Resource limits apply when admitting a new job, process, or connection. Existing
output buffers, negotiated connections, open database handles and provider
profiles keep the policy under which they were created; reloading neither kills
active work nor changes a saved provider's endpoint or credential reference.
Theme, workspace selection and other user preferences remain in the workbench
profile, separate from runtime policy.
