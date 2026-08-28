# SpecCode

**规范即代码（Spec-as-Code）** 工程软件——AI 编程 Agent 的「设计约束层」。把架构、运维、产品、质量、工程、非功能**六维规范**代码化为可版本化、可被 Agent 逐字段消费的规范，作为开发的「风向标」约束/指挥 AI agent 开发，而非替代 agent。正向「规范 → 代码」约束 Agent 开发；反向「代码 → 规范」从存量项目恢复架构、检测腐化。

> 产品定位详见 `../SpecCode设计PRD.md`（V3.0）；技术规格详见 `../SpecCode技术设计.md`（V1.3）；工作架构（用户旅程）详见 `../SpecCode 工作架构.md`；算法开发详见 `../SpecCode架构恢复算法开发.md`（V1.1）。

## 架构（三层解耦 · 单内核多外壳）

**视图 A · 单内核多外壳**：外壳（apps/web 画布 + apps/cli + apps/electron）↕ 服务层（spec-server，HTTP/JSON）↕ 内核（Rust 领域 + 基础设施，依赖反转，不感知外壳）。

**视图 B · 内核按成熟度分**：

```
crates/core/   主线（完善）：spec-library（六维规范库：建库 + v6 检索）· spec-harness（Agent 约束：教/拦/查/治理）
                             · spec-server（App Server + CLI bins）· spec-scan（tree-sitter AST）
                             · spec-llm（LLM 接入）· spec-config（统一配置 + 词表 CLI）· spec-tui（TUI 客户端）
crates/arch/   架构内核（独立演进）：spec-domain（规范 IR + 确定性规范引擎 + 基线 + codecheck）
                             · spec-algo（纯算法结构逆向）· spec-algo-llm（LLM 结构逆向）
```

## 规范库（spec-library）

六维规范库（架构/运维/产品/质量/工程/非功能）。**规范本体 = git 仓库文件（真源）**，`library.db` 为派生索引（SQLite 单表 + FTS5 + build_hash，可确定性重建）。

- **建库**：切分（512/1024 token，语义边界）→ 六维分类（确定性打分器权威 + 微模型软信号）→ 图关联（显式引用 + 隐式引用证据闸）→ 语义提炼（概述 brief/key_points/when_to_use + keywords 受控选词）→ 构建。
- **检索（v6）**：**L2 无损子串匹配**为核心 + **分层词表**（核心词表编目 / 拓展词表语义桥）共同召回候选节，**打分模型**（cover/density/struct）提准，**簇设计**（同文档分片合并，提高 TOP-10 命中率）。
- **上下文治理**：三级内容模型（壳 L0 定位 / 概述 L1 判真 / 核 L2 精读）+ 1024 token 分片 + read 截断（≤1024）+ 渐进式查询——模型先判读概述再精读，防错读与过量读。
- **微模型仅建库期**：GLM-4-Flash 建库（概述/词表/维度软信号），检索/拦截路径零 LLM、零 embedding，可复现可审计。

## Agent 约束层（spec-harness）

按 Harness Engineering 范式（Agent = Model + Harness）实现「教 / 拦 / 查 / 治理」闭环：任务前置注入规范知识概述（教）→ 计划门禁 + 写码后结构校验（拦）→ 确定性校验 guard-validate / /api/check（查）→ 架构师豁免裁决（治理）。坚持「确定性核心 × LLM 黑盒」、模型无关。

## 目录结构

```
SpecCode/
├── Cargo.toml            # Rust workspace
├── spec-config.yaml      # 统一配置（llm / build / retrieve / vocab）
├── crates/
│   ├── core/             # 主线（完善）
│   │   ├── spec-library/ # 六维规范库：建库 + v6 检索（library.db + FTS5 + 簇 + 消费协议 v2）
│   │   ├── spec-harness/ # Agent 约束 Harness：教/拦/查/治理
│   │   ├── spec-server/  # App Server + CLI bins（gen-arch / guard-validate / speccode…）
│   │   ├── spec-scan/    # 基础设施：tree-sitter AST 扫描（extract_deps）
│   │   ├── spec-llm/     # 基础设施：LLM 接入（LlmClient）
│   │   ├── spec-config/  # 统一配置（spec-config.yaml）+ 词表管理 CLI
│   │   └── spec-tui/     # TUI 客户端（Agent 会话 + 规范库检索）
│   └── arch/             # 架构内核（独立演进）
│       ├── spec-domain/  # 规范 IR + 确定性规范引擎 + 基线 + codecheck
│       ├── spec-algo/    # 纯算法结构逆向（骨架 + 模块内 Bunch 聚类）
│       └── spec-algo-llm/ # LLM 结构逆向（未分组证据 → LLM → 蓝图硬约束）
├── apps/
│   ├── web/              # 外壳：浏览器画布（React Flow + Monaco）
│   ├── cli/              # 外壳：CLI / CI 入口
│   └── electron/         # 外壳：Electron 壳（占位）
└── docs/                 # 项目内文档
```

## 开发

```bash
# 构建内核 + 服务层
cargo build

# 启动服务层（本地 Web 服务，127.0.0.1 绑定）
cargo run -p spec-server

# TUI 客户端（Agent 会话 + 规范库检索）
cargo run -p spec-tui

# 浏览器外壳（apps/web）
cd apps/web && npm install && npm run dev
```

> 参考实现：`../architect-pilot/`（v0.54 结构逆向旧实现，仅作参考）。
