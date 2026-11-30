# Vityo

**Vityo 是面向 Styio 的 Agent-Native 桌面 IDE。**

Vityo 把源码编辑、权威语言/编译/运行事实，以及可审查的 Agent 协作统一到一个可信工作台。当前生产客户端是基于 Zed GPUI 的原生 Rust 桌面应用，目标平台为 macOS、Linux 和 Windows。

Repository: <https://github.com/SymPolicy/Vityo>

## 当前架构

`products/vityo_app/` 是单主进程 Rust GPUI 工作台：

- `vityo-kernel`：持久 workspace state 与 revision 事实
- `vityo-workspace`：受边界约束的文件系统、索引、搜索与事务服务
- `vityo-runtime`：进程、输出流与 PTY 管理
- `vityo-agent-host`：ACP host 原语
- `vityo-core`：配置、workspace、toolchain、language service 与 Agent 服务编排
- `vityo-theme` / `vityo-ui`：设计令牌与基础控件
- `vityo-editor` / `vityo-flow` / `vityo-workbench` / `vityo-app`：编辑器、Flow 画布、工作台壳与可执行入口

隔离或外部拥有的能力按需以独立子进程运行：`vityo-coding-agent`、`styio_lspd`、`pafio`、`styio`，以及经授权的 PTY shell。`products/vityo_app` 不把 `vityo_coding_agent` 当作 Cargo crate 依赖；它只发现并启动 `vityo-coding-agent` 可执行文件。规范化 wire schema 保留在 `packages/vityo_agent_protocol/schema/acp-v1.schema.json`。

已退役的 Flutter/Dart 客户端已归档到仓库之外，不再是生产实现。`prototype/` 手写 JavaScript 原型是永久保留的独立源码资产，保留 `prototype/index.html`、`prototype/editor.html`、依赖治理和测试；它不是默认生产客户端。

## 构建、测试与运行

要求 Rust 1.100 或更新版本。

```bash
cargo test --manifest-path products/vityo_app/Cargo.toml --workspace
cargo build --manifest-path products/vityo_app/Cargo.toml --bin vityo
cargo run --manifest-path products/vityo_app/Cargo.toml --bin vityo
```

macOS release app bundle：

```bash
./packaging/macos/build-app-bundle.sh
open products/vityo_app/target/release/Vityo.app
```

独立 Coding Agent：

```bash
cargo test --manifest-path products/vityo_coding_agent/Cargo.toml
cargo build --release --manifest-path products/vityo_coding_agent/Cargo.toml --bin vityo-coding-agent
```

仓库阶段入口：

```bash
python3 scripts/vityo.py privacy
python3 scripts/vityo.py architecture
python3 scripts/vityo.py test
python3 scripts/vityo.py build --platform macos
```

## 产品与运行时边界

- Vityo IDE 拥有 workspace revision、源码编辑、Flow projection、诊断呈现、执行编排、权限呈现与变更审查。
- Vityo Coding Agent 拥有 provider/model 配置执行、ReAct coding loop、工具策略和 Agent session。
- IDE 不直接连接模型 provider，也不导入 Agent 运行时实现；未连接 Agent 时仍保持本地编辑、分析、运行和诊断能力。
- API token 只写入操作系统钥匙串；`provider.json` 保存 secret reference，不保存 token 明文。

文档入口见 [docs/README.md](docs/README.md)。架构决策见 [ADR-0023](docs/adr/ADR-0023-native-rust-gpui-desktop-client.md)。默认客户端细节见 [products/vityo_app/README.md](products/vityo_app/README.md)。
