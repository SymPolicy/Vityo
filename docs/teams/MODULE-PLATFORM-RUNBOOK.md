# Module / Platform Runbook

**Purpose:** 提供 module host、platform capability、六端 runner 与分发路径的日常维护入口。

**Last updated:** 2026-12-13

## Mission

负责 module manifest、capability matrix、平台过滤、六端 runner 和 distribution path。该团队不拥有上游合同本身，也不替 iOS 平台规则做未经文档化的承诺。

## Owned Surface

Primary paths:

1. `products/vityo_app/crates/vityo-app/`：原生桌面入口。
2. `products/vityo_app/crates/vityo-kernel/`：持久化、修订与事务约束。
3. `products/vityo_app/crates/vityo-workspace/`：工作区作用域和文件服务。
4. `packaging/`：桌面构建与分发。
5. `docs/specs/DISTRIBUTION-CHANNEL-POLICY-SCHEMA.md`

Key SSOTs:

1. `系统架构 -> ../design/Vityo-System-Architecture.md`
2. `仓库边界 -> ../specs/REPOSITORY-MAP.md`
3. [运行时配置](../specs/RUNTIME-CONFIG.md)

## Daily Workflow

1. 修改 `ide.workspace` 时分别验证文件字节数、目录条目数和监听事件数。资源限额不能扩大已授权的工作区范围。
2. 用 `runtime_config_hot_reload` 验证同一文件服务的连续操作：超限写入被拒绝，放宽上限后成功；
   含未知键的配置保留最近有效快照，删除配置文件则恢复内置默认值。
3. 修改 `ide.kernel` 时检查事务、工作区与文档标识符以及插入文本和结果缓冲区的字节上限。
   `busyTimeoutMs` 在打开数据库连接时生效；验证新值时新建连接，不要中断正在进行的事务。
4. 修改平台或模块能力时，在激活前检查 manifest、权限、信任和平台可用性。未知特权默认拒绝；
   模块不能通过 UI 绕过检查，也不能把提供方凭据或工具循环引入 IDE。
5. 分发变更需同步核对打包清单、安装和回滚行为。记录实际测试的平台，不从桌面结果推断移动端能力。

## Change Classes

1. Small: 局部 capability/filter 修正或 runner 配置调整。跑对应 crate 的定向测试。
2. Medium: manifest 字段、module lifecycle、平台可见性、uninstall reclaim 标志或分发策略变化。补 schema 和测试目录映射。
3. High: iOS/Android/desktop 执行路线、模块安装卸载语义、staged update 语义或 distribution policy 变化。走协调 review。

## Required Gates

Minimum:

```bash
cargo test --locked --manifest-path products/vityo_app/Cargo.toml -p vityo-workspace --test runtime_config_hot_reload
cargo test --locked --manifest-path products/vityo_app/Cargo.toml -p vityo-kernel
python3 scripts/check-linux-packaging-gate.py
python3 scripts/check_security_baseline.py
python3 scripts/repo-hygiene-gate.py --mode tracked
```

## Cross-Team Dependencies

1. Adapter / Contracts 必须 review 任何 platform payload、toolchain state 或 project graph handoff 变化。
2. Runtime / Agent 必须 review 会影响 runtime surface 可见性的 capability 变化。
3. Docs / Delivery 必须 review 分发策略、里程碑和测试目录更新。
4. Theme / UX 必须 review 平台切换、module library 或 capability 展示层变更。

## Handoff / Recovery

Record:

For module package-store and platform bootstrap changes, include the host matrix used for verification: Windows native, WSL Debian, Docker Linux, or the exact blocker for any missing host.

1. 变更影响的平台和 module surface。
2. 更新过的 manifest、matrix 和 schema。
3. 已确认的 iOS-safe / non-iOS-only 路径。
4. 下一个平台验证步骤与回滚点。

### 2026-06-25 — Compilation fixes (architecture alignment audit)

- `file_system_provider.dart`, `browser_virtual_file_system_provider.dart`, `memory_file_system_provider.dart`: Added direct import of `file_system_adapter.dart` (`FileSystemCompatibility` not available through transitive import); implemented `supportsScheme()` override required by `implements FileSystemProvider`.
- `file_system_operation_result.dart`: Rewrote sealed-class object patterns to `is`/`as` type checks for Dart SDK compatibility; added explicit `const` constructor for sealed superclass.
- No behavioral changes. All existing API contracts preserved.

2026-07-31: Completed the `agent.surface.basic` protocol-only migration. The manifest now activates the presentation-owned Agent Workbench entrypoint and advertises only Agent Client, collaboration-projection, and workspace-transaction capabilities; provider adapters and profile injection are explicitly disabled. The capability matrix retains the same six-platform availability and distribution policy.
