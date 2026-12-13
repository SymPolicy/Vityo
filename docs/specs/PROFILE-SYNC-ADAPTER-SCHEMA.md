# Profile Sync Adapter Schema

**Purpose:** Define the local-only boundary of the draft IDE preference schema, separate from Agent settings.

**Last updated:** 2026-12-13

**Status:** Design schema only. This does not claim an implemented general profile store.

## Local settings

`ProfileSyncAdapterSpec` describes local preference records. The IDE must be usable
without an account. Loading or saving a preference does not initiate network traffic.

| Field | Constraint |
|---|---|
| `adapterId`, `schemaVersion`, `displayName`, `moduleId`, `distributionPolicyRef` | Identify the schema, module and distribution policy. |
| `mode` | `local_only` |
| `transport` | `none` |
| `recordScopes` | Nonempty subset of `theme_profiles`, `keybinding_profiles`, `workspace_preferences`, `shell_profiles` |
| `conflictPolicy` | `local_authoritative` by default. Manual conflict resolution must not discard local edits. |
| `syncTriggers` | `app_start`, `profile_save`, `manual_sync` describe local reconciliation only. |
| `status` | Optional `lastSyncAt` and a redacted `lastError`. |

## Validation

Reject unsupported modes or transports. Keep the last usable local settings if a
record is invalid. Do not serialize credentials, authentication material, Agent
prompts, provider presets, model settings or fallback routes as IDE preferences.

The corresponding local record groups are `themeProfiles`, `keybindingProfiles`,
`workspacePreferences` and `shellProfiles`. The IDE owns these preferences, not
the Agent runtime.
