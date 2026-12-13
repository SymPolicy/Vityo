# Adapter / Contracts Runbook

**Purpose:** 提供 adapter 合同、integration 层以及上游 `styio` / `pafio` handoff 文档的日常维护入口。

**Last updated:** 2026-12-13

## Mission

负责 `Vityo` 自己拥有的 adapter 合同、integration layer 以及对上游的 required handoff。该团队不规划上游内部实现，也不降低前端产品语义去适配临时实现。

## Owned Surface

Primary paths:

1. `products/vityo_app/crates/vityo-core/src/toolchain.rs`：外部工具探测与执行。
2. `products/vityo_app/crates/vityo-agent-host/src/acp.rs`：ACP 会话、消息与事件队列。
3. `docs/contracts/`
4. `docs/external/for-styio/`
5. `docs/external/for-pafio/`
6. `docs/specs/AGENT-PROVIDER-ADAPTER-SCHEMA.md`
7. `docs/specs/PROFILE-SYNC-ADAPTER-SCHEMA.md`

Key SSOTs:

1. `Contracts README -> ../contracts/README.md`
2. `For Styio README -> ../external/for-styio/README.md`
3. `For Pafio README -> ../external/for-pafio/README.md`
4. `仓库边界 -> ../specs/REPOSITORY-MAP.md`

## Daily Workflow

配置合同只记录本地偏好和已发布的接口。检查配置样例不包含凭据或 Agent 私有状态，并在集成概览中区分已交付接口与实现细节。

Maintained contracts trace to the product specification, architecture decisions, and
test catalog. Transient external execution plans are not repository contract sources
or required inputs to validation.

1. 先判断当前变更属于产品自有合同、对上游的 handoff，还是 integration layer 的消费适配。
2. 合同变化先改 `docs/contracts/` 或对应 schema，再改消费层和测试目录映射。
3. 上游缺能力时，把缺口记在 `external/for-styio/` 或 `external/for-pafio/`，不要直接在前端层静默降级产品语义。
4. 若 contract 与既有计划或实现冲突，先显式指出冲突，再改文档和代码。
5. `vityo-core/src/toolchain.rs` 是 IDE 后端工具链边界；跨产品消息只通过 `vityo_agent_protocol`，不得新增隐式解析或路由。
6. integration 层的卫生修复如果改变了 workflow selection、runtime event replay 或 overlay 文件系统枚举覆盖，也要同步记录到本 runbook 或对应合同文档，避免代码表面和交接说明漂移。
7. 对 manifest section、target kind、dependency source kind、toolchain source 这类离散 wire value，优先使用共享映射表或 enum helper，不要在多个 parser/adapter 里复制字符串判断。
8. 对 blocked-result、missing-binary、cloud-only fallback 这类 adapter 返回值，优先收成共享 helper，避免 execution / toolchain / runtime adapters 各自维护一份近似但会漂移的消息和状态。
9. project graph、dependency source、deployment 和 toolchain state 都必须通过 published payload / adapter contract 进入前端，不允许读 `pafio` 私有目录或解析 human stderr。
10. `LanguageServiceAdapter` 的 symbol / reference / definition / rename 字段属于编辑器核心合同；本地 token-derived fallback 可以先实现体验，但 adapter handoff 必须保留 declaration range、usage range、declaration-vs-usage 标记、`unresolved-reference` range 和 rename `TextEdit` 计划，不能退化成纯字符串搜索或前端静默改写。
11. Adapter contract changes must update the final owner path and keep `python3 scripts/check_product_line_boundaries.py` passing.
12. `ProjectGraphSnapshot` 字段来源置信度与 owner-adapter schema 属于 adapter 合同字段；变更时必须同步 `docs/contracts/`、对应 Rust model、focused adapter tests、agent/UI 消费说明，不能只改文档或只改代码。
13. Local ownership is fixed: Pafio metadata and workflow JSON provide project
    facts, and Styio machine contracts provide compiler and language facts.
    No adapter may reconstruct one owner's facts from another owner's private
    files or legacy routes.
14. Agent integration is protocol-only: Vityo owns source revisions, Styio analyze/test/run facts, change previews, and workspace transactions; Vityo Coding Agent or another compatible Agent owns model/provider access, tool loops, policy, durable sessions, and multi-Agent orchestration.
15. The IDE-side provider/controller migration is complete. Agent plans, permissions, workspace
    proposals, and receipts cross only `packages/vityo_agent_protocol`; removed provider profiles,
    tool dispatchers, policy stores, and contribution kinds are not adapter aliases.
16. 原生客户端通过 `vityo-agent-host` 监督 ACP 子进程。按[运行时配置合同](../specs/RUNTIME-CONFIG.md)
    核对 `ide.agentHost.pollBatchMessages`（每次取出的完整消息数），不要将其当成字节数。
    单条消息与缓冲区分别受 `maximumMessageBytes` 和 `maximumBufferedBytes` 约束。
    调整上限时同时验证两端，覆盖超限拒绝与下一批消息仍能取出的场景。
17. 工具探测按 `ide.toolchain.probeOutputBytes` 限制输出，按 `probeReadChunkBytes` 分块读取。
    `executionPollIntervalMs` 只控制轮询间隔，不是执行期限。不要因轮询未得到新输出而重启命令。
18. Interactive Flow Hero consumes revision-bound Styio semantic flow facts and source-edit
    proposals through the language-service boundary. Pafio metadata is not program data flow.
    Source transactions remain authoritative through rewire validation, rejection, cancellation,
    undo, and stale-result handling. These are selected targets in ADR-0020, not implemented
    adapter capabilities; connect deterministic acceptance with each later implementation.

## Change Classes

1. Small: 合同说明补全、integration 层局部适配或 handoff 文案清理。更新相应索引。
2. Medium: schema 字段、adapter failure 语义、capability snapshot、payload parser、project workflow selection、manifest section parsing、wire-value 映射、runtime event surface 或共享协议变化。补测试目录映射。
3. High: 主合同分层、责任边界、上游 handoff 模式变化。走协调 review 并补 ADR。

## Required Gates

Minimum:

```bash
cargo test --locked --manifest-path products/vityo_app/Cargo.toml -p vityo-core -p vityo-agent-host
python3 scripts/check_product_line_boundaries.py
python3 scripts/repo-hygiene-gate.py --mode tracked
```

## Cross-Team Dependencies

1. Shell / Editor、Runtime / Agent、Module / Platform 都必须 review 自己消费到的合同变化。
2. Docs / Delivery 必须 review 任何 handoff、里程碑和测试目录映射更新。
3. Theme / UX 在 contract 影响展示层时应共同 review。
4. 若合同变化涉及长期架构边界，必须同步 ADR。

## Handoff / Recovery

Record:

1. 变更的是哪类合同或 handoff 文档。
2. 哪些消费团队已经适配，哪些还未适配。
3. 已补的 schema、计划、测试目录条目。
4. 仍待上游确认的缺口与下一步动作。

2026-06-25: contracts/README.md 更新 — CacheContract 正式列为第九份已发布合同。Vityo-Implementation-Gaps.md 中此前误标为 Closed 的 Remote/browser/virtual providers 与 Cache Contract 已校正为 Partially implemented。



2026-07-31: Updated `UserFacingWorkflows.md` to the completed protocol-only Agent Client,
collaboration, MCP/context, Workbench, and workspace-transaction paths. Removed current-contract
references to the retired IDE provider/controller implementation.

2026-08-11: Updated the Agent workflow contract after the desktop daemon cutover. `vityod` is the
sole IDE-side ACP process/session and MCP authority; Flutter retains typed projections, permission
presentation, change preview, and workspace-transaction presentation.

2026-09-04: Registered the unapproved Styio observable-language consumer plan. Static snapshot,
delta/query/lineage, and runtime-correlation intake remain gated by accepted upstream fixtures.
Styio owns the observable wire semantics; Vityo owns version-aware decoding, bounded caches,
degradation, and projection. The generic runtime-event shell and the Pafio-backed project graph do
not become competing semantic protocols, and no implementation or `prototype/` change has started.

2026-09-05: Published `ObservableTopologyAdapter` and implemented V1 static-topology intake. Recorded
confirmed producer constants (machine-info key `observable_static_snapshot`, schema v1, five required
capabilities, Pafio `--emit-observable-static-snapshot` / `--observable-capability`). V2/V3 remain
fixture-gated. No `prototype/` change.

2026-09-05: Extended `ObservableTopologyAdapter` for producer delta and lineage intake. Recorded
delta constants and confirmation status (`snapshot-delta` / `producer-lineage` confirmed in
machine-info `optional_capabilities`; CLI `--observable-parent-snapshot` confirmed; delta artifact
suffix `.observable-delta.json` and receipt `observable_static_snapshot.delta` confirmed). Identity
is the producer `s1_` snapshot identity. Bounded query remains deferred. No `prototype/` change.

2026-09-05: Implemented V3 runtime-events overlay intake. Recorded confirmed transport constants
(`runtime_events` machine-info, receipt `outputs.runtime_events_path`, Pafio
`--emit-runtime-observation`), migrated generic runtime-event intake from retired v1 parsers to v2
envelopes, and left live tailing deferred. No `prototype/` change.

### Task-resource Consumer Checks

Use the [test catalog](../assets/workflow/TEST-CATALOG.md) for execution and
observation cases. Compare the [Pafio workflow contract](../external/for-pafio/Pafio-Workflow-Success-Payloads.md)
with `run_pafio_command` and the workbench actions. Run and Test use the
workspace root, not an explicit manifest. CLI support for build or `plan.*`
does not prove that the workbench offers Build or reads those fields.
Verify success, failure and recovery against the actual consumer.

2026-10-12: Independent task-resource review restored canonical owner-path coverage
and controller-owned current-result checks. The daemon control transport now
propagates peer EOF/error to pending requests without a healthy-work deadline or
automatic request replay; explicit reconnect remains caller-owned.
