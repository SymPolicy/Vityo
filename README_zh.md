# Vityo

**Vityo 是面向 Styio 的 Agent-Native 桌面 IDE。**

当前生产客户端是基于 Zed GPUI 的原生 Rust 桌面应用，目标平台为 macOS、Linux 和 Windows。它将源码编辑、workspace revision、语言诊断、编译运行事实、Flow projection 与可审查 Agent 协作放入同一个单主进程工作台。

## 架构

`products/vityo_app/` 包含 Rust workspace：

- 后端核心：`vityo-kernel`、`vityo-workspace`、`vityo-runtime`、`vityo-agent-host`、`vityo-core`
- GPUI 表现层：`vityo-theme`、`vityo-ui`、`vityo-editor`、`vityo-flow`、`vityo-workbench`、`vityo-app`

`vityo-coding-agent`、`styio_lspd`、`pafio`、`styio` 和授权 PTY shell 按需作为独立子进程运行。桌面客户端不依赖 `vityo_coding_agent` crate，只通过可执行文件与 ACP 协作。规范化 schema 是 `packages/vityo_agent_protocol/schema/acp-v1.schema.json`。

Flutter/Dart 客户端和手写 JavaScript 原型均已退役并归档到仓库之外；二者都不是当前生产客户端。

## 构建与验证

```bash
cargo test --manifest-path products/vityo_app/Cargo.toml --workspace
cargo build --manifest-path products/vityo_app/Cargo.toml --bin vityo
cargo run --manifest-path products/vityo_app/Cargo.toml --bin vityo
```

macOS 打包：

```bash
./packaging/macos/build-app-bundle.sh
open products/vityo_app/target/release/Vityo.app
```

更多说明见 [README.md](README.md)、[PRODUCT.md](PRODUCT.md) 与 [products/vityo_app/README.md](products/vityo_app/README.md)。
