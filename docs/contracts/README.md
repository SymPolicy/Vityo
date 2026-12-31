# Contracts Docs

**Purpose:** Define the current contract entry points for Vityo and compatible external owners.

**Last updated:** 2026-12-01

The normative Agent wire contract is `packages/vityo_agent_protocol/schema/acp-v1.schema.json`. Current external-owner integration requirements live under `../external/for-styio/` and `../external/for-pafio/`.

The older Dart implementation adapter contracts are preserved only in `../history/flutter-vityod-era/docs/contracts/`; they are historical design evidence and are not current implementation contracts.

## Rules

1. Current contracts must be implementation-language neutral or explicitly versioned wire schemas.
2. Vityo must not depend on upstream private storage, private ABI, compiler internals, or provider SDKs.
3. Missing upstream capability is represented as a structured blocked or degraded state.
4. A contract change requires synchronized producer, consumer, schema, documentation, and focused verification updates.
