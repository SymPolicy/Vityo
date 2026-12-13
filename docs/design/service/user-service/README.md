# User Service

**Purpose:** Describe the boundary between local IDE preferences and the components that consume them.

**Last updated:** 2026-12-13

The editor, workspace, file operations and available local tools must not require login.
Local preferences are not a prerequisite for opening a workspace.

## Responsibilities

The application shell presents preferences. Configuration readers validate settings;
the storage layer owns persistence. An unavailable or invalid preference must not prevent
local editing. Report errors without including preference contents or private paths.

## Boundaries

Language services own semantic facts. Tool discovery belongs to the toolchain.
The Agent runtime owns model selection and authentication. IDE preferences must not
contain provider secrets or prompts. The [local preference schema](../../../specs/PROFILE-SYNC-ADAPTER-SCHEMA.md)
defines design constraints, not a claim that a general profile store ships today.
