# SpecCode

**规约即代码（Spec-as-Code）** 工程软件——架构与产品设计共同「指挥」AI agent 开发。设计意图以可版本化的规约（`architecture.yaml`）存在，作为「风向标」约束/指挥开发，而非替代 agent。

> 产品定位详见 `../SpecCode设计PRD.md`（V3.0）；技术规格详见 `../SpecCode技术设计.md`（V1.0）；算法开发详见 `../SpecCode架构恢复算法开发.md`（V1.1）。

## 架构（三层解耦 + 内核成熟度分组）

**视图 A · 单内核多外壳**：外壳（apps/web 画布 + CLI）↕ HTTP ↕ 服务层（spec-server）↕ 内核（Rust 领域 + 基础设施）。

**视图 B · 内核按成熟度分**（2026-08-22）：

```
crates/core/   主线（完善）：spec-library（规约库）· spec-harness（Agent 约束）· spec-server（服务+CLI）
                             · spec-scan（tree-sitter）· spec-llm（LLM 适配）
crates/arch/   架构内核（未完善未推广）：spec-domain（规约 IR + 确定性规范引擎 + 基线）
                             · spec-algo（纯算法结构逆向）· spec-algo-llm（LLM 结构逆向）
（spec-eval 已移除，2026-08-22 转 Python 脚本——架构恢复评估 = 技术探索非正式）
```

## 目录结构

```
SpecCode/
├── Cargo.toml            # Rust workspace
├── crates/
│   ├── core/             # 主线（完善）
│   │   ├── spec-library/ # 规约库：六维建库 + 检索（library.db + FTS5 + 图扩散 + 澄清）
│   │   ├── spec-harness/ # Agent 约束 Harness：教/拦/写后校验/计划门禁
│   │   ├── spec-server/  # 服务层 + CLI bins（App Server + gen-arch/guard/speccode…）
│   │   ├── spec-scan/    # 基础设施：tree-sitter AST 扫描（extract_deps）
│   │   └── spec-llm/     # 基础设施：LLM 接入（LlmClient）
│   └── arch/             # 架构内核（未完善未推广，独立演进）
│       ├── spec-domain/  # 规约 IR + 确定性规范引擎（原规则引擎）+ 基线 + codecheck
│       ├── spec-algo/    # 纯算法结构逆向
│       └── spec-algo-llm/ # LLM 结构逆向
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
