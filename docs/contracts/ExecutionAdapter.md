# ExecutionAdapter

**Purpose:** 冻结 compile/run 会话与其机器输出；`Vityo` 的保存、运行、debug console 与 runtime surface 都围绕本合同消费结果。

**Last updated:** 2026-10-11

## 1. Session Contract

### 1.1 `ExecutionSession`

1. `sessionId`
2. `kind`
3. `unitRange`
4. `status`
5. `statusMessage`
6. `diagnostics[]`
7. `stdoutEvents[]`
8. `stderrEvents[]`

### 1.2 `ExecutionLogEvent`

1. `timestamp`
2. `origin`
3. `message`



1. top-level `returncode`
2. top-level `message`
3. top-level `stdout`
4. top-level `stderr`
5. `payload` 或 `error_payload`
6. `payload.session_id`
7. `payload.runtime_events[]`
8. `payload.diagnostics[]`
9. `payload.stdout`
10. `payload.stderr`

## 2. Required Behaviors

1. 能明确区分 `succeeded / failed / blocked / running`。
2. diagnostics 必须结构化返回，不允许只靠 stderr 文本解析。
3. 如果某条执行路径当前未发布，adapter 必须返回 `blocked` 和清晰原因。
4. 单文件 scratch 路径与项目路径可以拥有不同实现，但都必须落在同一 session 合同上。

## 3. Product Assumptions

1. 主线先支持 `CLI Adapter`。
2. `FFI Adapter` 是统一本地原生接入标识，不绑定某个专门的仓库名。

## 4. Local Project Invocation Ownership

The production route sends check/build/test/run through vityod to the selected
Pafio and Styio executables. Its current outcome belongs to the originating
workspace, component selection, document and source revision. Edits invalidate
the current success projection; delayed results remain historical and are not
relabelled as current. A failed invocation clears current success while prior
artifact files remain available.

Consume the returned plan/output references described in
[Pafio Workflow Success Payloads](../external/for-pafio/Pafio-Workflow-Success-Payloads.md).
Stable cache identity must not be used to reconstruct invocation paths. Dry
runs preserve previous artifacts and do not consume an earlier receipt. The
existing snapshot/runtime consumers use the same daemon process manager in
production. Concurrent publications retain independent ownership; only explicit
cancellation cancels active work. Observation-off execution remains supported
after observed runs, and diagrams remain read-only.
