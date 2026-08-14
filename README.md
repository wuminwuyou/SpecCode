# SpecCode

**规约即代码（Spec-as-Code）** 工程软件——架构与产品设计共同「指挥」AI agent 开发。设计意图以可版本化的规约（`architecture.yaml`）存在，作为「风向标」约束/指挥开发，而非替代 agent。

> 产品定位详见 `../SpecCode设计PRD.md`（V3.0）；技术规格详见 `../SpecCode技术设计.md`（V1.0）；算法开发详见 `../SpecCode架构恢复算法开发.md`（V1.1）。

## 架构（Codex 三层解耦）

```
外壳层（TypeScript）    apps/web（浏览器 MVP：React Flow 画布 + Monaco）· apps/cli · apps/electron（后置）
        ↕ HTTP / WebSocket (JSON)
服务层（Rust App Server） crates/spec-server（结构逆向/增量检查/护栏查询/规约管理 API）
        ↕ 直接调用（同进程）
内核层（Rust 领域 + 基础设施） crates/spec-domain（规约 IR + 规则引擎 + 基线）· spec-scan（tree-sitter）
                        · spec-algo（结构逆向）· spec-llm（LLM 适配）
```

## 目录结构

```
SpecCode/
├── Cargo.toml            # Rust workspace（内核 + 服务层）
├── crates/
│   ├── spec-domain/      # 内核·领域：规约 IR + 规则引擎 + 基线
│   ├── spec-scan/        # 内核·基础设施：tree-sitter AST 扫描
│   ├── spec-algo/        # 内核·领域：结构逆向算法（骨架/模块发现/组装）
│   ├── spec-llm/         # 内核·基础设施：LLM 接入（可配置）
│   └── spec-server/      # 服务层：App Server（本地 Web 服务）
├── apps/
│   ├── web/              # 外壳：浏览器 MVP（React Flow + Monaco）
│   ├── cli/              # 外壳：CLI / CI 入口
│   └── electron/         # 外壳：Electron 壳（后置，占位）
└── docs/                 # 项目内文档
```

## 开发

```bash
# 构建内核 + 服务层
cargo build

# 启动服务层（本地 Web 服务，127.0.0.1 绑定）
cargo run -p spec-server

# 外壳（apps/web）
cd apps/web && npm install && npm run dev
```

> 参考实现：`../architect-pilot/`（v0.54 结构逆向旧实现，仅作参考）。
