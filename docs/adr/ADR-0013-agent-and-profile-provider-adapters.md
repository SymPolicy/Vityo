# ADR-0013: AI And Profile Integrations Use Provider Adapters

**Purpose:** Separate provider-neutral IDE preferences from model and credential handling in the Agent runtime.

**Last updated:** 2026-12-13

**Status:** Agent-provider decision superseded by [ADR-0019](./ADR-0019-vityo-is-the-styio-agent-native-ide.md).

**Date:** 2026-04-12

## Context

The IDE needs a stable integration boundary independent of the selected model or provider.

## Decision

The IDE communicates with a compatible Agent through the versioned Agent protocol.
The Agent runtime owns provider configuration, authentication and model routing.
An IDE preference must never become a second source of provider configuration.

## Alternatives

Embedding a provider in the IDE would couple editor preferences to authentication and
model selection. A provider-specific preference format would also prevent independent
updates to the Agent.

## Consequences

Local editing remains available without an Agent. The [profile schema](../specs/PROFILE-SYNC-ADAPTER-SCHEMA.md)
is a local-only design constraint, not a general profile implementation. It excludes
Agent prompts, credentials, model presets and fallback routes.
