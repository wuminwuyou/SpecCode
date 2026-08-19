---
version: 1.2.0

type: design
---

# SpecCode 技术设计文档

> 服务 PRD（SpecCode设计PRD.md）的 MVP 实现。
> 参考：现有《SpecCode内核设计.md》为旧实现参考（帮助理解已实现的结构逆向/IR 生成）。

| 文档版本 | V1.3 |
| :--- | :--- |
| 对应 PRD | V3.0 |
| 开发阶段 | MVP 完成（M1-M5）→ 阶段二（规约推广） |
| 目标 | 为 MVP 实现提供技术规格：架构、选型、数据、功能模块、里程碑；同步已实现状态 |
| V1.3 变更 | §1 架构更新双外壳（工作台 Electron 已实现 + 控制台浏览器）+ 规约库；§1.5 新增双外壳/规约库/检索决策；§2.1 规约库 SQLite 选型；§2.2 前端栈（Monaco 本地化/react-arborist/Markdown 预览）+ Electron 已实现；§5 里程碑标记完成 + 阶段二；§6 多外壳/横向拓展推进状态 |
| V1.2 变更 | §4.1.1 分阶段确认闭环（L2 先确认再进 L3）：L2 = 架构师意图高层模型，确认反哺算法（视点校准/腐化参照），与算法线（LLM/ADR）并行 |
| V1.1 变更 | §3.3 基线存储收录 ArchUnit 参考（freeze 冻结 ↔ 基线快照/增量判定、规则 DSL ↔ 分层校验、ignoreDependency ↔ exemptions）|

---

## 0. 定位与范围

### 0.1 本文档目的

将 PRD 的「能力 / 功能」描述落地为「如何实现」的技术规格——包括系统架构、技术选型、核心数据、各功能模块的技术设计。**PRD 回答「做什么」，本文档回答「怎么做」**。

### 0.2 覆盖范围

- **阶段一 MVP（M1-M5）**：结构逆向 + 画布 + 规则校验 + 增量检查 + 护栏 + 演进闭环；
- 技术栈：Rust 内核 + TypeScript 业务/视觉 + tree-sitter。

### 0.3 文档边界

| 不覆盖 | 去向 |
| :--- | :--- |
| 结构逆向的算法细节（四信号、聚类、B-LCC 等） | 独立算法文档（架构恢复算法） |
| 阶段二（产品设计规约）、阶段三（Agent 蜂群） | PRD 1.2 产品演进 |
| 历史实现细节 | 保留在《SpecCode内核设计.md》作参考 |

### 0.4 阅读指引

- **先读第 1-3 章**（系统架构 / 技术选型 / 核心数据）——任何功能的开发都需要；
- **按需进入第 4 章**（对应 PRD 3.1-3.6 的功能模块技术设计）；
- **第 5 章**给出 MVP 里程碑（M1-M5）到功能模块的映射，指导开发顺序。

---

## 1. 系统架构

### 1.1 架构总览（分层架构 + 依赖反转）

SpecCode 自身采用**分层架构（Layered Architecture）**，遵循**依赖反转原则**：核心领域层不依赖任何外部框架，所有外部能力（AST 解析、LLM 调用、画布渲染）均通过适配器接口接入。

架构数据采用**两层文件分离**策略，架构定义与渲染布局独立存储、互不耦合：

| 文件 | 职责 | 格式 | 消费者 |
|:---|:---|:---|:---|
| `architecture.yaml` | 规约定义（结构层 + 规则层） | YAML | 内核（IR + 规则引擎）+ LLM |
| `layout.yaml` | 渲染布局（坐标、样式、视口） | YAML | React Flow 画布（前端） |

```mermaid
flowchart TB
    subgraph SHELL["外壳层 (Shell) - 客户端"]
        direction TB

        subgraph SHELL_ROW[" "]
            direction LR

            S1["工作台外壳（已实现）<br/>三栏 IDE 工作台 → Electron 桌面壳<br/>文件树/画布/Monaco/Agent 面板"]
            S2["控制台外壳（浏览器）<br/>规约库可视化/编辑/版本化 + 治理"]
            S3["CLI / CI<br/>增量检查 + 护栏入口"]
        end
    end

    subgraph SVC["服务层 (App Server) - Rust"]
        direction TB

        subgraph SVC_ROW[" "]
            direction LR

            V1["结构逆向 API"]
            V2["增量检查 API"]
            V3["护栏查询 API"]
            V4["规约管理 API"]
        end
    end

    subgraph KERNEL["内核层 (Kernel) - Rust 领域 + 基础设施"]
        direction TB

        subgraph KERNEL_ROW1[" "]
            direction LR

            K1["规约 IR<br/>结构层 + 规则层实体"]
            K2["规则引擎<br/>校验 / 基线 / 分层校验"]
            K3["结构逆向<br/>IR 生成器（代码→规约）"]
        end

        subgraph KERNEL_ROW2[" "]
            direction LR

            K4["AST 扫描<br/>tree-sitter"]
            K5["构建工具<br/>Maven / Gradle"]
            K6["LLM API<br/>自定义模型 / 内网开源"]
        end

        subgraph KERNEL_ROW3[" "]
            direction LR

            K7["存储 / Git / 缓存"]
            K8["hooks 接入<br/>Claude Code PreToolUse"]
        end

        ARCH["统一消费 architecture.yaml<br/>规约定义 + 约束规则合并为一文件"]
    end

    SHELL -- "HTTP / WebSocket (JSON)" --> SVC
    SVC -- "直接调用（同进程 / FFI）" --> KERNEL
    KERNEL --> ARCH
```

> **约束层双轨（2026-08-19 补充）**：内核的约束层（引擎 + 护栏 + 教）有两条轨道——**硬约束**（规则引擎 + Hook/CI，结构型规约确定性拦截）与**软约束**（软 Skill 写前注入 + LLM Warning 校验，语义型规约）。两轨都消费规约库（阶段二），按规约阵营分流。详见 §4.5 双轨约束。

### 1.2 模块划分与依赖

采用 **Codex 式「内核 / 服务 / 外壳」三层解耦**（参考 OpenAI Codex app-server 模式——单 agent、多入口）：

| 层 | 技术模块 | 对应 PRD 功能 |
| :--- | :--- | :--- |
| **外壳层**（客户端） | React Flow 画布 + 规约编辑器（浏览器 MVP / Electron 后置）、CLI/CI 入口 | 3.2 规约编辑与确认、3.4 增量检查 |
| **服务层**（App Server） | 结构逆向 API、增量检查 API、护栏查询 API、规约管理 API | 3.1-3.5 的对外能力出口 |
| **内核层**（Rust） | 规约 IR、规则引擎（校验/基线/分层校验）、结构逆向、复杂度、扫描、LLM 接入、存储 | 3.1、3.3、3.6 的核心逻辑 |

> **解耦原则**：外壳只是客户端（不含业务逻辑），通过服务层调内核；内核不感知外壳存在，可被任意客户端（浏览器/Electron/CLI/CI）平级消费。新增入口只需在服务层加一个客户端，内核不变。

### 1.3 进程边界与通信

- **外壳层（客户端）**：工作台外壳（三栏 IDE 工作台 → Electron 桌面壳，**已实现**）/ 控制台外壳（浏览器，规约库治理）/ CLI、CI——通过 HTTP / WebSocket（JSON）调用服务层，**不直接碰内核**；
- **服务层（App Server，Rust）**：把内核能力暴露为 API（结构逆向 / 增量检查 / 护栏查询 / 规约管理）；可同时服务多个客户端，是「单内核、多入口」的汇聚点；
- **内核层（Rust）**：规约 IR、规则引擎、结构逆向、复杂度、扫描——零外部框架依赖，被服务层直接调用（同进程 / FFI），不感知外壳；
- **通信边界**：外壳 ↔ 服务层通过 HTTP/WebSocket（JSON）；服务层 ↔ 内核同进程或 FFI（JSON）。MVP 阶段外壳 = 浏览器，服务层 = 本地 Web 服务。

> **参考**：此模式与 OpenAI Codex app-server 一致——Rust 内核 + app-server 服务层 + 多外壳（CLI/IDE/桌面/云端）平级消费。

### 1.4 数据文件

```
.speccode/
└── .architecture/           ← 架构业务域（规约 + 架构域数据）
    ├── architecture.yaml    ← 架构规约（结构层 + 规则层），内核 + LLM 消费的唯一数据源
    ├── layout.yaml          ← 渲染布局（前端独占，内核不碰、LLM 不传）
    ├── baselines/           ← 基线快照（内核读写）
    ├── cache/               ← AST 扫描缓存（内核读写）
    └── reports/             ← 增量检查结果（内核写入）
```

> **规约分维度目录**：`.speccode/` 为项目数据根目录，其下每个子目录 = 一个**业务域**。**架构业务域在 `.architecture/`**——架构规约（architecture.yaml）+ 架构域数据（layout/baselines/cache/reports）统一收在该目录下。未来产品设计域（`.product/`）、协议域（`.protocol/`）各自独立目录，互不混存。

### 1.5 关键架构决策

> **MVP 聚焦**：MVP 的核心目标不是「架构治理」，而是**把架构作为 spec 规范 agent 开发**——完成「规约 → 结构逆向 → 校验 → 护栏 → 反馈」的功能闭环并验证。架构决策围绕这一目标展开。

| 决策点 | 选择 | 理由 |
| :--- | :--- | :--- |
| **规约即代码** | 架构以 `architecture.yaml` 形式存在（结构层 + 规则层） | 规约可版本化、可被 agent 逐字段消费，作为「风向标」约束/指挥开发（对应 PRD 1.2） |
| **两层文件分离** | `architecture.yaml`（规约）+ `layout.yaml`（布局）独立存储 | 逻辑与渲染解耦；内核只读 architecture.yaml，不碰布局；layout.yaml 可删除不影响运行 |
| **分层 + 依赖反转** | 领域层（Rust）不依赖外部框架，外部能力通过适配器接口接入 | 核心领域逻辑纯净、可测试；扫描/LLM/画布均可替换 |
| **双内核 + 模式选择** | 结构逆向有两个独立内核：`spec-algo`（纯算法，零 LLM）+ `spec-algo-llm`（LLM 版，证据提取→Prompt Contract→LLM 判断）；**模式由架构师选择**，两种内核代码完全隔离（§9.7 硬约束）| 架构师自主决定恢复方式（产品不替架构师做决定）；纯算法零 LLM 兜底、LLM 辅助高准确率；隔离防互相污染 |
| **Rust 内核 + TS 应用/呈现** | 性能敏感的内核用 Rust，业务/UI 用 TypeScript | 内核（扫描/规则/复杂度）性能与零依赖；业务/UI 生态丰富、开发快 |
| **内核 / 服务 / 外壳三层解耦** | 内核（Rust）→ 服务层（App Server，Rust）→ 外壳（浏览器/Electron/CLI） | 参考 Codex app-server：单内核、多入口；新增外壳不改内核，为 IDE 化铺垫 |
| **单二进制交付** | 内核 + 服务层编译为单一二进制 | 私有化部署友好；外壳是纯客户端，可独立演进 |
| **分层校验** | 结构层确定性校验（零 token）+ 规则层按需 LLM 校验 | 把 token 开销压到最小；LLM 只处理必须语义理解的部分（对应 PRD 3.4） |
| **双通道护栏** | hooks 自动触发（首选）+ 查询接口主动调用（兜底） | 不依赖外部 agent 的 hooks 状态，保证护栏可用性（对应 PRD 3.5） |
| **双外壳并行（2026-08-18）** | 工作台外壳（三栏 IDE 工作台 → Electron 桌面壳，web 先行 + Electron 打包，CC/Codex 模式）+ 控制台外壳（浏览器，规约库可视化/编辑/版本化 + 治理）| 单内核多外壳：内核/服务层不变，外壳可追加；工作台服务开发者、控制台服务架构师 |
| **规约库（阶段二，2026-08-18）** | 独立于项目的规约存储/索引/共享层（团队 git 仓库）：文件系统 + SQLite 薄索引（壳）+ 三层版本化（整库 git + semver + lockfile）| 多规约类型（六维）跨项目共享/版本化；服务控制台外壳；详见《SpecCode 规约库设计.md》|
| **检索方式（2026-08-19）** | **三通道确定性（零模型）**：壳精确（SQLite B-tree）+ 词法（FTS5/BM25）+ Agent grep；**不用 RAG/embedding**（包体积 + 不可靠）| 符合"确定性核心"；FTS5 补 grep 词法模糊；agentic 检索补语义模糊 |

> **桌面交付**：工作台外壳的 **Electron 壳已实现**（apps/electron：main.mjs + preload + 启动器），加载 web 工作台 + 代理 /api → 服务层；为后续 IDE 化（类似 Cursor / Claude Code）铺垫——详见 2.2 应用选型。

---



## 2. 技术选型

### 2.1 内核（Rust）

| 组件 | 选型 | 说明 |
| :--- | :--- | :--- |
| AST 解析 | **tree-sitter** | 多语言 grammar（**已实现 java/rust/ts** 提取器 java_tree / rust_tree / ts_tree，py/go/cs 待）；Rust 原生绑定 |
| YAML 解析 | serde_yaml | architecture.yaml 解析/序列化 |
| 规则引擎 | 自研 | 半结构化规则 + 分层校验（确定性 + LLM） |
| 结构逆向 | 自研（参考算法文档） | IR 生成器，算法细节独立管理 |
| **规约库索引（阶段二）** | **rusqlite + FTS5** | SQLite 薄索引（nodes/edges/versions）+ FTS5/BM25 词法检索；新 crate `spec-library`（见《SpecCode 规约库设计.md》）|
| CLI | clap 等 | arch-check / speccode 命令 |

### 2.2 应用 / 呈现（TypeScript）

| 组件 | 选型 | 说明 |
| :--- | :--- | :--- |
| 画布 | React Flow | 唯一渲染引擎，架构图渲染 + 编辑（规约库图复用）|
| 编辑器 | Monaco（**本地化加载**，无 CDN）| 多文件编辑（扩展名→language 映射 + Markdown 分栏预览）|
| 文件树 | react-arborist | VS Code 式资源管理器（目录默认折叠）|
| 表单 | React Hook Form | 规则定义 |
| **工作台外壳** | **Vite + React + Tailwind 4，三栏 IDE 工作台** | 已实现：文件树 / 画布 / 多文件编辑器 / 底部面板（问题·architecture.yaml·规约校验）/ Agent 治理面板骨架 |
| **桌面壳（已实现）** | **Electron**（apps/electron：main.mjs + preload + 启动器）| Web 先行 + Electron 打包（CC/Codex 模式）；dev 加载 vite / prod 静态服务 + 代理 /api；内核 + 服务层不变 |
| **控制台外壳（阶段二）** | 浏览器 Web 控制台 | 规约库可视化/编辑/版本化 + 治理（规约库画布、版本化时间线）——新设计 |
| **MVP 形态** | **本地 Web 服务 + 浏览器** | 本地 Web 服务（启动后浏览器访问）验证「规约 → 校验 → 护栏」闭环；浏览器是外壳，通过 HTTP/WebSocket 调服务层（App Server）|

### 2.3 LLM 接入

- **可配置、用户付费**：LLM 调用支持自定义模型（用户配置 URL + API Key，或接入企业私有化开源模型），费用由用户承担；
- **分层校验**：结构化规则确定性校验（零 LLM），纯语义文本规则按需触发 LLM；
- **token 优化**：精简注入 prompt、可选用低参数量但功能达标的模型；
- **已实现（2026-08-16）**：`spec-llm` 提供 DeepSeekClient（ureq，OpenAI Chat Completions 兼容）+ `LlmClient::complete` trait；API key 走环境变量 `DEEPSEEK_API_KEY`，模型默认 deepseek-v4-flash（max_tokens 32000 / temperature 0.1），可配置。服务对象含结构逆向（LLM 版内核 spec-algo-llm）与语义规则校验（M3 后）——见 4.1 双内核表。

### 2.4 复杂度方案

- **采用业界已有方案，不自己造轮子**：环复杂度、认知复杂度、扇入扇出、距离主序列等；
- 架构级复杂度（腐化 / 边界不清）与代码级复杂度（维护管理）的指标选型，待查证业界标准后确定（技术细节归本文档后续章节或算法文档）。

---

## 3. 核心数据

> **设计依据**：本章核心数据基于新的「内核 / 服务 / 外壳」三层架构 + PRD 规约概念（规约 = 结构层 + 规则层，半结构化）重新设计，非旧文档迁移。**规约是内核与外壳之间的唯一数据契约**——外壳读取/编辑规约、内核消费规约校验，两者通过服务层 + architecture.yaml 交互。

### 3.1 规约格式（architecture.yaml）

规约 = **结构层 + 规则层**，合并存储于单个 `architecture.yaml`（YAML，可版本化、可被 agent 逐字段消费）：

```yaml
# .speccode/.architecture/architecture.yaml
version: "1.0"
projectId: "my-java-project"

# ============ L1 系统层 = 元信息（非结构层，规约标题） ============
system:
  name: "MyJavaProject"
  type: "单体"                 # 单体 / 模块化单体 / 微服务
  description: "示例项目，按 DDD 分层组织"

# ============ 结构层（Structure）——记录「系统实际是什么」 ============
# L2 模块层（modules，第一级）
modules:
  - id: m-present
    name: "展示层"
    level: 0
    # L3 组件层（components，第二级）
    components:
      - id: c-order-api
        name: "订单API"
        packages: ["com.company.project.controller.order"]
  - id: m-domain
    name: "领域层"
    level: 1
    components:
      - id: c-order
        name: "订单核心"
        packages: ["com.company.project.domain.order"]

relations:
  - id: rel-1
    from: c-order-api
    to: c-order
    weight: 1

# ============ 规则层（Rules）——描述「系统必须/不许怎样」，混合结构 ============
rules:
  # 结构化规则：可确定性校验（结构 + 语义共同组成）
  - id: r-g-001
    scope: GLOBAL          # GLOBAL → from/to 指向 module（L2）
    type: DENY
    from: m-infra          # 统一 from/to（不区分 fromModule/fromComponentId）
    to: m-domain
    description: "基础设施模块不能依赖领域模块"      # 标题（便于检索）
    text: "基础设施模块不能依赖领域模块，因为领域模块是核心业务..."   # 实际内容（为什么）
  - id: r-l-001
    scope: LOCAL           # LOCAL → from/to 指向 component（L3）
    type: ALLOW
    from: c-order
    to: c-db
    description: "订单核心允许直接访问数据库"
    text: "订单核心是数据密集型，允许直连数据库以简化事务"

  # 纯语义规则：无结构化部分，需 LLM/人工校验
  - id: r-s-001
    type: SEMANTIC
    description: "跨模块直连例外"
    text: "性能优化时允许跨模块直连，但需架构师评审"
```

> **结构层 vs 规则层**：结构层记录「事实」（模块/组件/依赖的实际定义）；规则层记录「约束」（必须/不许怎样）。规则层采用**混合结构**——一条规则由「结构化字段 + 语义描述」共同组成，结构与语义不分离（详见 3.2）。
>
> **术语（对齐逆向工程四级粒度）**：`modules` = L2 模块层（第一级）、`components` = L3 组件层（第二级）、`system` = L1 系统层（元信息）。`layer/card` 为废弃自造词。

#### 3.1.1 规约版本管理

规约版本控制**以 Git 为边界**（与代码同仓管理）：

- **MVP（个人独立开发）**：Git 管理 architecture.yaml，commit 历史即版本演进；`version` 字段记录格式版本，但**不严格校验**（宽松——MVP 格式可能迭代，严格校验会频繁打断）；
- **后置（团队协作）**：必须同版本规约——拉取 Git 检测版本号，有新版本提醒更新；未及时更新者提交 PR 时的处理（版本冲突）为团队协作范畴，MVP 后深究；
- **版本设计说明（后置）**：每次规约变更/新增需写说明（工程规范），MVP 阶段 Git commit message 足够，结构化版本说明后置。

> **MVP 边界**：MVP 聚焦个人独立开发，规约 = Git 管理 + 宽松版本校验；团队版本管理（版本号检测、新版本提醒、PR 版本冲突）留待团队协作阶段。

规则层采用**混合结构**：每条规则「结构化部分（机器校验）+ 语义部分（人/agent 理解）」同处一个节点，不采用外键关联拆分。

**字段约定**：

| 字段 | 作用 | 说明 |
| :--- | :--- | :--- |
| `scope` | 类型划定 | `GLOBAL` → from/to 指向 module（L2）；`LOCAL` → from/to 指向 component（L3）（统一字段，不区分 fromModule/fromComponentId）|
| `type` | 规则类型 | `ALLOW` / `DENY`（结构化）；`SEMANTIC`（纯语义）|
| `from` / `to` | 约束方向（统一字段）| 由 `scope` 决定指向 module 还是 component |
| `description` | 标题（检索用）| 类似内容标题，便于检索/展示 |
| `text` | 实际内容（人/agent 读）| 规则的实际内容、为什么这么定 |

**两种形态**：

| 形态 | 结构 | 校验方式 |
| :--- | :--- | :--- |
| **结构化规则** | `scope + type + from/to` + `description/text` | 结构化字段确定性校验（零 LLM）；语义部分供人/agent 理解 |
| **纯语义规则** | `type: SEMANTIC` + `description/text`（无 from/to）| LLM / 人工 |

> **规则来源分层**：反向生成自动推断（纯机器只能推断结构化规则，语义部分待补）→ 架构师确认 / 补充语义描述或纯语义规则（人工或 LLM 介入）。

### 3.3 基线存储

基线用于「存量项目渐进治理」——旧代码不报、新增/修改才拦截：

```
.speccode/.architecture/baselines/
└── baseline-<projectId>.json   ← 首次检查时的「已知违规」快照
```

- **内容**：`knownViolations[]`（首次扫描的所有违规）+ 基线时的 commit 标识；
- **增量判定（以 Git 为边界）**：采用成熟方案（参考 Cursor 等 AI 编辑器的 diff 机制）——
  1. `diff(当前工作区, 基线 commit)` → 得到变更文件集合；
  2. 仅对变更文件跑检查 → 得到本次违规集合；
  3. 新增违规 = 本次违规 - 基线已知违规（按唯一键 `ruleId + from + to` 匹配）；
  4. 已知违规 = 本次违规 ∩ 基线已知违规 → 不阻断；
- **存量违规处理**：基线内已知违规 **CI/PR 不阻断**（不影响合并），但**在画布/报告中持续展示为「存量技术债」**（可追踪、逐步消化）——不是完全消失，也不是每次阻断；
- **更新**：`rebase` 更新基线（存量违规逐步消化，持续收敛而非清零）；
- **存储参考**：增量判定机制参考 AI 编程 IDE 的 diff / 快照实现（见 5.7 并发一致性）。

> **参考实现：ArchUnit（Apache 2.0，TNG 维护，规则引擎设计参考，2026-08-15 收录）**——完整机制见《SpecCode架构恢复算法开发.md》§6.6。本节基线设计与 ArchUnit `library/freeze` **逐点对应**：
> - **冻结机制**：`FreezingArchRule` 包装规则 + `ViolationStore`（已知违规快照，默认文本文件）+ `ViolationLineMatcher`（比较当前 vs 已知违规，**只报新增**）——对应本节 `baseline-<projectId>.json` 已知违规快照 + 增量判定（`ruleId + from + to` 唯一键匹配）；
> - **规则引擎范式**：规则（`layer().definedBy(pkg)` + `whereLayer("X").mayOnlyBeAccessedByLayers("Y")`）编译为**依赖谓词** `DescribedPredicate<Dependency>`（origin/target 匹配层包）→ 遍历所有依赖输出违规（带源码位置）——**分层校验（§3.1）可借鉴此「约束→依赖谓词→遍历检查」模式**；
> - **豁免**：`ignoreDependency(origin, target)`（匹配的依赖忽略）——对应 `exemptions`；
> - **边界**：ArchUnit 是验证引擎（规则**人工写**），不自动恢复架构——本设计用算法恢复 rules 后，验证层复用其范式。

### 3.4 文件布局

```
.speccode/
└── .architecture/           ← 架构业务域（规约 + 架构域数据）
    ├── architecture.yaml    ← 规约（结构层 + 规则层），内核 + LLM 消费的唯一数据源
    ├── layout.yaml          ← 渲染布局（外壳独占，内核不碰、LLM 不传）
    ├── baselines/           ← 基线快照（内核读写）
    ├── cache/               ← AST 扫描缓存（内核读写）
    └── reports/             ← 增量检查结果（内核写入）
```

> **规约分维度目录**：`.speccode/` 为项目数据根目录，其下每个子目录 = 一个**业务域**。**架构业务域在 `.architecture/`**——架构规约（architecture.yaml）+ 架构域数据（layout/baselines/cache/reports）统一收在该目录下。未来产品设计域（`.product/`）、协议域（`.protocol/`）各自独立目录，互不混存。

**文件归属（三层视角）**：

| 文件 | 外壳 | 服务层 | 内核 |
| :--- | :--- | :--- | :--- |
| `.architecture/architecture.yaml` | 读（渲染规约）+ 编辑保存 | 转发读写 | 读（校验/结构逆向）|
| `.architecture/layout.yaml` | 读写（画布状态）| 转发 | 不碰 |
| `.architecture/baselines/` | — | 转发 | 读写 |
| `.architecture/cache/` | — | — | 读写 |
| `.architecture/reports/` | 读（展示结果）| 生成 | 写 |

**权限模型（MVP 简化）**：
- **文件归属表即权限边界**——定义了「每个文件由哪层读写」（架构师编辑规约、系统读写基线/缓存、人看报告）；
- **MVP 单人场景**：架构师与开发是同一人的不同动作，无需角色权限系统；角色权限（谁能编辑规约、谁能只读）后置到团队协作阶段；
- **预留**：`.architecture/architecture.yaml` 可能有防误操作的特殊保护（关键文件确认 / 只读锁定），留待后续讨论，不进 MVP。

### 3.5 数据一致性（三层架构下的并发）

> **MVP 简化**：单客户端为主，多外壳并发读安全，并发写以「最后写入 + 提示」处理（参考 IDE diff/快照，见 PRD 5.7）。完整锁 / 冲突合并后置。

- **架构.yaml 一致性（保存冲突提示）**：外壳（画布编辑）与服务层/内核（校验）共享同一文件——MVP 以「单写者 + 保存时提示冲突」处理：
  ```
  架构师在画布编辑规约 → 点「保存」
  服务层检测「编辑开始时的文件 hash」 vs 「当前文件 hash」
    ├── 没变 → 直接保存（正常）
    └── 变了 → 弹「保存冲突」提示：
           「文件已在别处被修改
            选择：覆盖 / 重新加载最新」
  ```
  - **覆盖**：用编辑的版本覆盖（丢弃外部改动）；**重新加载**：丢弃编辑、加载最新；
  - **合并**（手动对比）MVP 不做——需三方合并引擎，团队协作阶段再引入；
- **基线一致性**：`rebase` 时若外部有增量检查在读，避免覆盖——MVP 简化串行处理。

---

## 4. 功能模块技术设计

> 各功能模块对应 PRD 3.1-3.6，按「内核 / 服务层 / 外壳」三层标注职责。**服务层（App Server）是外壳与内核之间的汇聚点**——外壳不直接碰内核。

### 4.1 规约生成（结构逆向）——对应 PRD 3.1

**目标**：存量项目 → architecture.yaml（结构层 + 规则层），作为规约驱动的第一个入口。

| 层 | 职责 |
| :--- | :--- |
| **内核** | 代码扫描（tree-sitter）→ 结构逆向（推断层级/模块/依赖）→ 生成规约（含自动推断的结构化规则）；复杂度画像（架构级）|
| **服务层** | `POST /gen-arch`：接收项目路径 → 调内核 → 返回规约草案 |
| **外壳** | 展示规约草案（画布渲染）→ 架构师确认/修改 → 保存正式规约 |

**结构逆向（已有基础 + 优化方向）**：

```
已有基础（v0.55 管线）：
  扫描（tree-sitter）→ 骨架（目录前缀剥 + 外部筛除）
    → 模块发现（目录段提取 + B-LCC 稠密核心）
    → 组装（card = module@skeleton → edges → rules）→ Architecture IR

算法优化方向（基于 Bunch，自下而上图聚类）：
  Bunch 的 MDG 聚类 + MQ/TurboMQ 目标函数 + 搜索算法（爬山 / GA）
  → 优化「模块发现」环节（替代目录段提取，解决模块化架构过度拆分）
  → 与骨架（Stage 1）结合，形成「骨架定边界 + 图聚类定模块」的混合策略
  → 算法开发与记录见独立文档《架构恢复算法开发》（Bunch 优化）
```

**IR → 规约映射**（v0.55 输出 → 新混合结构 schema）：

| v0.55 IR | 新规约 schema | 说明 |
| :--- | :--- | :--- |
| `layers / cards` | 结构层 `modules[].components[]` | 层级/卡片 → L2 模块 / L3 组件 |
| `edges` | 结构层 `relations` | 依赖边 → relations |
| `rules`（自动推断）| 规则层（统一 from/to + scope）| 跨层依赖 → 结构化规则；语义部分留空待确认 |
| `uncertainties` | 待确认标记（画布确认输入）| 置信度/待确认 → 画布确认流程 |

**`/gen-arch` 契约**（含恢复模式选择，2026-08-16）：

```
请求：POST /gen-arch { "projectPath": "...", "mode": "pure" | "llm" }  # mode 由架构师选择
响应：{
  "mode": "pure" | "llm",
  "spec": { 规约草案（结构层 + 规则层）},          # pure=spec-algo；llm=spec-algo-llm
  "architectureType": "layered | modular-domains | ...",  # llm 模式：LLM 判定
  "uncertainties": [ { 待确认项 + 置信度 } ],      # llm 模式：ambiguous → 架构师裁决
  "complexity": { 复杂度画像（架构级）}
}
```

> 当前 CLI 形态：`gen-arch`（pure）/ `gen-arch-llm`（llm）两个 bin；API 层 mode 参数随 M2 服务层完善接入。

**确认流程状态机**：

```
规约草案（unconfirmed）→ 画布确认/修改 → 正式规约（confirmed）→ 写入 architecture.yaml
          ↑                                              │
          └────────────── 重新生成 / 修订 ───────────────┘
```

**两种算法内核并存（2026-08-16 落地，架构师自主选择模式）**：

| 内核 | crate | 算法 | 产出 | 模式 |
| :--- | :--- | :--- | :--- | :--- |
| 纯算法 | `spec-algo` | Bunch 骨架 + 模块内聚类 + 组装（v1.24 定稿）| 候选划分（恢复能力有限，零 LLM）| **模式 A**（用户自主选择，零 token）|
| LLM 版 | `spec-algo-llm` | 证据提取（包结构+命名角色+依赖方向）→ Prompt Contract 7 字段 → LLM 自由判断 → YAML 解析 → 组装 IR | 实际架构 + 架构类型 + 置信度 + 歧义标记 | **模式 B**（用户自主选择，需 API key）|

- **代码隔离（硬约束）**：LLM 版独立实现，只复用确定性事实层（spec-scan 扫描），不复用 spec-algo 意图推断层（候选/评分/视点判定）——§9.7；
- **LLM 客户端**：`spec-llm` DeepSeekClient（ureq + OpenAI Chat Completions），API key 走环境变量 `DEEPSEEK_API_KEY`，模型可配置；
- **CLI**：`gen-arch`（纯算法）+ `gen-arch-llm`（LLM 版）两个 bin，均扫描 → 恢复 → architecture.yaml + layout.yaml；
- **画布数据源**：服务层 `/api/layout` 读取 architecture.yaml → LayoutEngine → layout.yaml，前端渲染。当前默认指向 PetClinic（LLM 恢复结果）。

**关键点**：
- **算法细节**（四信号、Bunch 优化、B-LCC 等）归独立算法文档《架构恢复算法开发》，本文只定义职责与接口；
- **确认即产出**：架构师确认/修正后的规约才是最终结果（PRD 3.1）；
- **准确度**：纯算法（模式 A）50-60%、LLM 辅助（模式 B）70-80%+，确认闭环兜底；模式选择权在架构师（PRD 3.1）。

### 4.1.1 分阶段确认闭环（2026-08-15，L2 优先）

**设计**：结构逆向分阶段产出，**L2 模块层先确认，再进入 L3 组件发现**——把「确认即产出」从最终验收提前到分阶段中间确认（自动化算法 L2 是最大短板，确认直接补齐）：

```
Stage A: 算法恢复 L2 模块（骨架）→ 画布展示 → 架构师确认/修正（低成本，审查非创作）
   → 确认后的 L2 = 高层模型（架构师意图：视点选择 + 模块边界）
Stage B: 在确认的 L2 边界内做 L3 组件发现（边界准确 → 组件更准）
Stage C: 确认的 L2 vs 代码依赖 → 反射模型 → Divergence 腐化检测
Stage D: 组装 + 规则（确认边界 → GLOBAL/LOCAL 结构更准）
```

**为什么 L2 优先**：
- **L2 是架构师意图的最直接载体**（视点/模块边界），确认成本低——审查比创作容易，无需架构师从零画高层模型；
- **L2 边界准确后，L3 组件发现 / 腐化检测 / 规则生成全部受益**——自动化算法 L2 加权 ≈50%（最大短板），确认后 L3 在正确边界内聚类；
- 确认后的 L2 反哺算法：**视点校准**（多项目确认数据 → 学习视点信号）、**腐化参照**（高层模型）。

**与算法改进的关系**：分阶段确认是**产品流程**（人机协作，产出准确率 = 架构师认可度）；算法自动 80%（LLM/ADR）是独立算法线，两者并行、确认数据可校准算法线（详见《SpecCode架构恢复算法改进.md》）。

### 4.2 规约编辑与确认（画布）——对应 PRD 3.2

**目标**：可视化确认/编辑规约——规约是 agent（约束）与人（可读地图）的双重消费者。

| 层 | 职责 |
| :--- | :--- |
| **外壳** | React Flow 渲染架构图（主呈现）+ YAML 编辑（Monaco）+ 准确度旁路参考 + 编辑保存 |
| **服务层** | `GET /arch`（读规约）、`PUT /arch`（保存规约）、`GET /layout`、`PUT /layout` |
| **内核** | 不参与编辑（规约文件由服务层落盘），仅在保存时可选校验 |

**关键点**：
- **编辑保存**：外壳编辑规约 → 服务层落盘 → 内核可读（区分 PRD 3.1 的「架构确认」与 3.2 的「编辑保存」）；
- **layout.yaml**：外壳独占，内核不碰。

> **M3 可视化设计（2026-08-18 探讨稿，详见《SpecCode M3 可视化前端开发.md》——已定 A1/B2/B2-1/C2/D，待开发）**：
> - **A1 布局**：左画布 + 右栏（Monaco 编辑器 / 裁决列表 tab）+ 顶部项目打开器；底部状态栏（离线/校验统计/豁免数）
> - **B2 双向联动**：画布架构编辑（**重命名 + 删除 + 归属移动**，B2-1）→ `POST /api/spec/edit` 服务端结构化改 architecture.yaml → regen layout → 双向刷新（画布/编辑器/check）；Monaco 编辑保存带 hash 冲突检测（PUT base_hash ≠ 当前 → 409 → 前端「覆盖 / 重新加载」）
> - **C2 裁决**：侧栏违规（New）+ LOCAL ALLOW 候选列表 → 填 reason 豁免（写 exemptions.yaml）→ check 刷新违规消失；`/api/check` 改用 `load_arch_with_exemptions`（豁免规约级生效）+ 响应附 `allow_candidates`
> - **D 项目切换**：借鉴 IDE（Open Recent）——项目 = 含 `.speccode/.architecture/architecture.yaml` 的目录；`/api/projects` 扫描 + 前端"打开项目"式切换（一个窗口一个项目，切 = 全 API 重载）
> - **非核心**：`/api/guard`（retrieval HTTP）、Regenerate 确认弹窗、healthz 前端探活、baseline events 展示

### 4.3 规则引擎与基线——对应 PRD 3.3

**目标**：规则层半结构化 → 分层校验（确定性 + LLM），基线渐进治理。

| 层 | 职责 |
| :--- | :--- |
| **内核** | 规则引擎：结构化规则确定性校验 + 纯语义文本规则 LLM/人工判定；基线读写 |
| **服务层** | `POST /check`（校验）、`POST /baseline`（建基线）、`POST /rebase`（更新基线）|
| **外壳** | 规则定义界面（表单/画布连线）、冲突/违规展示 |

**关键点**：
- **分层校验**：结构化规则（A→B 禁止）确定性 gate（零 LLM）；纯语义文本（SEMANTIC）走 LLM（可配置）或人工；
- **基线**：首次建基线 → 已知违规不阻断 → 新增违规拦截 → rebase 持续收敛；
- **MVP 作用域**：规则定义 + 基线 + 增量拦截；豁免/冲突检测后置。

> **M2 定稿补充（2026-08-16，开源学习后，详见《SpecCode 约束层设计与开发.md》§2）**：
> - **基线唯一键 = `ruleId + hash(规则定义指纹) + from + to`**——规则语义变更 → 指纹变 → 键失效 → 显式触发「再基线」决策（对照 ArchUnit 用规则描述当 store key 的教训，防止静默放过新语义下的存量违规）；store 自动缩水（已修复违规自动移除、回归重新拦截）。
> - **豁免（exemptions）与基线正交**（对照 ArchUnit「冻结 ≠ 豁免」）：豁免 = 依赖级 (from,to) 判定**前过滤**（根本不算违规）；基线 = 存量仍检测但展示为技术债不阻断。M2 模型 + 过滤就位，LOCAL ALLOW「豁免候选」→ 真正豁免的架构师裁决闭环留 M3。
> - **空规则守卫**（对照 ArchUnit failOnEmptyShould）：规则引用未知对象 → 校验 warnings 显式暴露，scope 拼错的空转规则不静默通过。
> - **白名单 vs 黑名单**（ArchUnit 论证黑名单漏「绕过」）：机制已记录 + 文档解释为什么（见开发文档 §5），**采纳与否待深入研究**，M2 保留黑名单 GLOBAL DENY。

### 4.4 增量合规检查（CLI/CI）——对应 PRD 3.4

**目标**：pre-commit / CI 拦截新增/修改违规。

| 层 | 职责 |
| :--- | :--- |
| **内核** | 分层校验（结构层确定性 + 规则层 LLM）；增量扫描（仅变更文件）|
| **服务层** | `POST /check`（增量）、`GET /report`（结果）——CLI/CI 也是服务层的客户端 |
| **外壳** | CLI（pre-commit 终端反馈）、CI（结构化结果/PR 评论）、画布（违规展示）|

**关键点**：
- **反馈按消费方**：CI 系统（退出码 + 结构化违规）、开发者（终端即时反馈）、PR 审查者（PR 评论标注）；
- **LLM 校验可配置**：纯语义文本规则可选启用（用户付费/内网模型，见 2.3）；
- **同一套规则逻辑**：pre-commit 用确定性子集，CI 用完整校验，两者范围不同但逻辑一致。

### 4.5 编码护栏（agent 开发约束）——对应 PRD 3.5

**目标**：agent 写代码时遵循规约——写前查/写中校/写后检，双通道（hooks + 查询接口）。

| 层 | 职责 |
| :--- | :--- |
| **内核** | 写前查询（基于正式规约返回推荐位置+允许/禁止依赖）、写中校验（依赖方向）、写后检查 |
| **服务层** | `POST /guard/placement`（写前）、`POST /guard/validate`（写中）、`POST /guard/compliance`（写后）|
| **外壳** | hooks 接入（Claude Code PreToolUse/PostToolUse）——注入相关规约到 agent 上下文；查询接口（兜底）|

**关键点**：
- **双通道**：hooks 自动触发（首选，锚定 Claude Code CLI）+ 查询接口主动调用（兜底，产品可控）；
- **token 优化**：按目标文件裁剪相关规约片段，避免膨胀 agent 上下文；
- **纯语义规则注入 agent**：由 agent（LLM）自行判断，不额外消耗 SpecCode 侧 LLM。

> **实现方法补充（2026-08-16，详见《SpecCode 约束层设计与开发.md》§3）**：
> - **三阶段 = 教 / 拦·写中 / 拦·写后**：写前注入（生成 `rules-agent.md` 命令式规则清单，CLAUDE.md `@` 引入 / Codex 内联 AGENTS.md / Cursor globs，SessionStart 重水合）；写中（PreToolUse(Edit|Write) hook → 增量调 `/api/check` → deny，PostToolUse 兜底——复用 gstack /freeze 的 check-freeze.sh 骨架）；写后（pre-commit/CI → `/api/check` 只读 + 基线禁写，对应 ArchUnit allowStoreCreation=false）。
> - **设计原则**：prompt 里的规则是建议，hook/CI 里的规则才是约束。确定性裁决（规则引擎/基线）留 Rust 内核，hook 只做薄壳；LLM 只在判断不可替代处出现。

> **生成链路与初始化（2026-08-17 补充，功能细节）**：
> - **各产物生成方式**：
>   | 产物 | 生成方式 | 是否 LLM |
>   |---|---|---|
>   | `architecture.yaml`（规约本体）| 内核恢复：`gen-arch-llm`（LLM 恢复架构意图）/ `gen-arch`（纯算法）| ✅ 恢复阶段（LLM 参与恢复，非生成 skill）|
>   | `rules-thin.yaml` + `routes.yaml`（薄索引）| **确定性程序派生**：`gen-teach-index` 从 architecture.yaml 提取模块表 + DENY 约束 | ❌ 零 LLM（保证与规约一致，YAML 单一真相源）|
>   | `specguard SKILL.md` | 手写模板（参考 gstack 等 skill 设计模式）| ❌ 静态指令文件 |
>   | hook（specguard-hook.py）/ settings.json / CLAUDE.md | 手写脚手架（项目初始化配置）| ❌ |
> - **初始化命令规划：`speccode init`**（参考 spec-kit `specify init`、OpenSpec `openspec init`；对外 CLI 命名 2026-08-17 定为 `speccode` 超命令——`specguard` 名 npm 已被 5+ 项目占用弃用，见 CLI 文档 §speccode 命令树规划）：
>   - `speccode init [--project <dir>] [--mode greenfield|brownfield]`
>   - 一步完成：生成薄索引（调 gen-teach-index）+ 写 skill + hook + settings.json + CLAUDE.md `@` + 安装 pre-commit
>   - 当前初始化是手动的（补强项，待开发）；gen-teach-index 已实现（只生成薄索引）

> **双轨约束（2026-08-19 补充，对齐六维框架）**：约束层有**两条轨道**，对应规约的阵营（结构/语义）——现有 §4.5 只描述了硬约束轨道：
>
> | 轨道 | 规约阵营 | 消费机制 | 状态 |
> | :--- | :--- | :--- | :--- |
> | **硬约束（确定性）** | 结构型：架构 / 运维 | 规则引擎 + 护栏（Hook/CI）确定性拦截（GLOBAL DENY / LOCAL ALLOW / 豁免）| ✅ 已有（§4.5 现状）|
> | **软约束（生成式）** | 语义型：产品 / 质量 / 工程 / 非功能 | **软 Skill 写前注入（教）** + **LLM 辅助校验（Warning 提示，不阻断）** | ⏳ 待补（阶段二，衔接规约库）|
>
> **消费路由（阶段二，衔接规约库）**：规约按阵营分流——结构型 → 硬内核（规则引擎 + Hook/CI）；语义型 → 软 Skill（写前注入）+ LLM 校验（Warning）。语义规约穿"壳"（ID / 强度词 / 场景骨架）确定性寻址/版本/归属，核（正文）由 LLM 判断。
>
> **语义→结构降维（ArchUnit 四元组骨架）**：语义型规约能结构化降维的优先转硬约束（命名约定 / 注解 / 谓词 → 确定性校验），真剩的才走 LLM——见《两类规约处理分析》§5.1。

### 4.6 反馈修正与演进——对应 PRD 3.6

**目标**：harness 闭环总述——规约随开发持续校验、随架构演进持续修正。

| 层 | 职责 |
| :--- | :--- |
| **内核** | 腐化检测（架构级复杂度：边界/耦合/偏移）；复杂度画像 |
| **服务层** | `GET /health`（复杂度/偏移趋势）|
| **外壳** | 短周期反馈（agent 自纠错，承接 4.4/4.5）；长周期反馈（腐化告警 → 工程师裁定修订规约）|

**关键点**：
- **MVP 简化**：落地简单闭环（复用 4.1 复杂度 + 4.3 规则 + 4.4/4.5 检查），观察效果；
- **腐化 = 结构性退化**（区别于规则违规），复杂度计算用业界已有方案。

---

## 5. MVP 里程碑落地

> 对应 PRD 6.1 的功能依赖链（M1-M5），映射到第 4 章的功能模块。里程碑按「先有规约 → 能确认 → 能校验 → 能护栏 → 能闭环」组织。

| 里程碑 | 功能模块 | 三层职责 | 开发内容 | 交付物 | 状态 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **M1 结构逆向 + 画布渲染** | 4.1 + 4.2（渲染）| 内核：扫描 + 结构逆向；服务层：`/gen-arch`；外壳：画布渲染规约 | tree-sitter 扫描 → 结构逆向 → 生成规约草案；画布渲染（直观评估准确度）| `spec gen-arch` + 画布渲染 | ✅ 完成（含 rust/ts 多语言 AST + LLM 恢复）|
| **M2 规则校验核心** | 4.3 | 内核：规则引擎（分层校验）+ 基线；服务层：`/check`、`/baseline` | 规则定义（半结构化）+ 基线 + 增量拦截——校验中枢 | 规则引擎 + 基线 | ✅ 完成 |
| **M3 确认与编辑** | 4.2（确认流程）| 外壳：画布确认/修正 + YAML 双编辑 + 保存；服务层：`GET/PUT /arch` | 画布确认/修正/保存交互；**已完成**（三栏工作台 + 画布编辑 + 任意文件编辑器 + 规约专属 tab）| 画布确认流程 | ✅ 完成 |
| **M4 增量检查 + 护栏** | 4.4 + 4.5 | 内核：分层校验 + 护栏逻辑；服务层：`/guard/*`；外壳：CLI/CI + hooks | CLI/CI 增量拦截 + 护栏查询接口 + **约束层闭环（教/拦/豁免）** | CLI/CI + 护栏接口 | ✅ 完成（约束层 C-I 全实现）|
| **M5 闭环整合** | 4.6 | 跨层复用 | 端到端跑通 + 演进闭环演示 | 演示 demo | ✅ 完成（豁免裁决闭环）|

> **阶段二（规约推广，2026-08-18 起）**：MVP 已完成，进入规约库机制（独立 git + SQLite 薄索引 + 三层版本化 + 三通道检索）——设计定稿，待开发（见《SpecCode 规约库设计.md》）。

**开发顺序逻辑**：
- **M1**：一切前提（无规约则无后续），画布渲染并入（难度低 + 产出即验证）；
- **M2**：校验中枢（3.4/3.5 都依赖它），必须先有；
- **M3**：M1 已渲染规约，补确认交互（周期短）；
- **M4**：增量检查 + 护栏共享校验中枢，一起做省接口；
- **M5**：端到端验证 + 简单闭环。

> **时间预算**：单人 agent 辅助，1-1.5 个月（M1 ~2 周 / M2 ~2 周 / M3 ~0.5 周 / M4 ~2 周 / M5 ~1 周）。

---

## 6. 扩展点预留

> MVP 只做架构规约，但三层解耦架构为后续扩展预留接口。本节点明扩展方向，不展开实现。

### 6.1 横向拓展（规约类型适配器）

**目标**：从架构规约扩展到产品设计、协议规范等更多「规约」类型（PRD 阶段二）。

**预留点**：
- **规约模型抽象**：规约 IR 不绑定「架构」语义——结构层/规则层是通用概念，架构只是第一个实现；
- **适配器接口**：新增规约类型 = 定义该类型的「结构层解析 + 规则层校验」适配器，内核引擎不变；
- **服务层 API**：`/arch` 类接口抽象为通用 `/spec` 接口，按 `domainType` 路由到对应适配器。

> **已推进（2026-08-18）**：六维规约框架定稿（结构型=架构/运维；语义型=产品/质量/工程/非功能），《SpecCode 规约库设计.md》定稿（节点化存储 + SQLite 壳索引 + 双入口转换 + 三通道检索），阶段二实现按维度逐个补解析器/适配器。

### 6.2 蜂群地基（复杂度感知接口）

**目标**：Agent 蜂群（PRD 阶段三）靠确定性复杂度感知报告问题，而非 LLM 幻觉。

**预留点**：
- **复杂度画像接口**：4.1 已产出复杂度画像（架构级），内核保留 `FileComplexity[]` / `ModuleComplexity[]` 数据结构；
- **感知即地基**：MVP 的复杂度/腐化检测（4.6）是蜂群「底层 Agent 的眼睛」——数据结构稳定，蜂群直接消费。

### 6.3 多外壳接入（IDE 化）

**目标**：工作台（Electron）→ 控制台（浏览器）→ 更多入口（IDE 插件、云端），单内核多外壳（Codex 模式）。

**预留点**：
- **服务层协议稳定**：HTTP/WebSocket（JSON）已定，新增外壳只做客户端，内核不变；
- **外壳抽象**：外壳只依赖服务层 API，不感知内核实现——新增入口零内核改动。

> **已实现（2026-08-18）**：**双外壳并行**——工作台外壳（三栏 IDE 工作台 → Electron 桌面壳，apps/electron 已完成）+ 控制台外壳（浏览器，规约库治理，设计定稿待开发）；IDE 扩展外壳（VS Code/Theia）远期。
