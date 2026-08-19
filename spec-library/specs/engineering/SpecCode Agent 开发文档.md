---
type: design
---
# SpecCode Agent 开发文档

> **状态：探讨稿（2026-08-18）**——研究输出 + 通用 Agent 开发框架映射，供讨论后决策（当前不做代码工作）。MVP 范围已初步定调：**豁免审批闭环**（用户选择）。路线选择在 §8 待决策点讨论。
>
> 关联：《SpecCode M3 可视化前端开发.md》§3.5、《SpecCode 约束层设计与开发.md》、[CLI 使用文档](SpecCode CLI 使用文档.md)。

---

## 1. 背景与目标

**右栏 Agent 面板**目前是纯 UI 骨架（AgentPanel.tsx：Header + 占位消息 + 输入框，无状态无集成）。约束层（教/拦/豁免）已作为 **CLI + hooks 生态**完整实现并部署验证（CC/DS 模型无关）。面板要解决的是：**把约束层的活动（教注入 / 违规拦截 / 豁免裁决）变成可交互的图形界面**，让架构师在规约可视化工作台内完成监督与裁决。

**产品定位约束**（贯穿全文）：
- SpecCode 是 **spec coding 驱动的 SDD 产品**，差异化 = 确定性约束层（零 LLM 裁决），不是 agent 本身
- **确定性核心 × LLM 黑盒分层**——LLM 负责创造，确定性层（引擎/hook/CI）负责裁决
- **Agent 不能自豁免**——豁免决定权交架构师（AskUserQuestion / 面板审批卡）

**前端 = 自研 IDE 外壳**（2026-08-18 用户纠正，重要）：
- SpecCode 前端实现的是**自己的一套 IDE**（Codex "单内核多外壳"模式的**外壳**），**不影响内核功能与 CLI**（约束层/服务层/CLI 保持不变）
- **前端不消费 CC/Codex 的内置能力**——CC/Codex 虽有内置工具（文件/Shell/编辑），但前端独立外壳**用不了**，工具需外壳自己实现
- 已实现：文件编辑（/api/file + Monaco，中间栏多 tab）；**未实现**：Shell/代码执行/沙箱等 agent 工具（待决策实现时机）

## 2. 通用 Agent 开发框架（五步走 × 五大功能）与 SpecCode 映射

> 引入通用方法论作讨论基准。**关键判断：这套框架是"自研 agent loop"视角（对应路线 B），而 SpecCode 是自研 IDE 外壳 + 内核护栏层——外壳的能力（Brain/Tools/Orchestration）要么待外壳自建、要么已有，CC/Codex 内置不可复用；真正差异化自研的是 Guardrails（内核）。**这从方法论上再次支撑"避免大而全"（框架自身第一条原则）。

### 2.1 五步走

| 步骤 | 通用内容 | SpecCode 落地形态 | 归属 |
|---|---|---|---|
| **① 需求定义与架构设计** | 明确角色与边界、核心任务，**避免大而全**；选编排框架 + 基础 LLM | Agent 边界 = "规约驱动开发中的执行者"；编排框架/LLM = CC/Codex 生态；SpecCode 目前只做且只能做护栏 + 可视化 | **本档 §4 路线决策（D1）** |
| **② 核心功能开发** | 结构化提示词 / 知识库 RAG / 工具集成 / 记忆系统 | 提示词=教（CLAUDE.md+skill+rules-thin）；RAG=检索（retrieval YAML 切片）；**工具=前端 IDE 自研（文件编辑 /api/file+Monaco 已有；Shell/执行待实现；不可用 CC/Codex 内置）**；记忆=会话上下文 + 规约文件 + 基线审计 | 约束层已有 + 外壳待建 |
| **③ 测试与评估** | 离线评估 / LLM-as-a-Judge + 人工复核 / 链路追踪 | `speccode eval`（剧本集→拦截率/泄露率/误拦率）已有；链路追踪=基线 events（action ADDED/REMOVED + commit 审计轨迹）| 约束层已有 |
| **④ 部署与上线** | 封装 API / 容器化 / 流式 / 异步 / 并发限流 | MVP 本地 Web 服务（127.0.0.1）非容器化；流式=SSE（事件桥）；异步=长任务后置 | 面板事件桥待建（SSE）+ 已有 /api |
| **⑤ 运维与持续演进** | 全链路监控 / 日志 / 反馈闭环 | 约束层事件日志 + 违规/豁免监控面板；eval 重跑做护栏健康度 | 部分待建 |

### 2.2 五大核心功能映射

| 通用 Agent 能力 | SpecCode 对应 | 归属 |
|---|---|---|
| 🧠 **推理与规划（Brain）** | agent loop（意图理解/任务拆解/计划）——**对前端不可复用 CC/Codex loop**（独立外壳）| 外壳待建（D1 定形态）；外部 agent 在终端跑时面板不消费 |
| 💬 **记忆系统（Memory）** | 短期 = 会话上下文；**长期 = 规约文件自身**（architecture.yaml/exemptions 即持久记忆）+ 基线 events 审计 | 已有 |
| 🔌 **工具调用（Tools）** | **前端 IDE 自研**：文件编辑 = /api/file + Monaco（已有）、Shell/执行/沙箱（**未实现，待决策**）；**SpecCode 专属工具 = retrieval（按需检索 YAML 切片）+ guard-validate（预检）**；**不可用 CC/Codex 内置工具** | 外壳自建 + 约束层已有 |
| 🗂️ **工作流编排（Orchestration）** | 前端 agent 编排（待 D1 定形态）；SpecCode 的编排 = **约束层四步闭环**（教/拦/豁免/提交门禁）——**内核不变** | 外壳待建 + 约束层已有 |
| 🛡️ **安全与护栏（Guardrails）** | **约束层（教/拦/豁免）——SpecCode 的差异化核心**。通用框架里护栏是"附加项"，SpecCode 里是**主产品** | 自研已有 |

> **映射结论**：通用框架中 Brain/Memory/Tools/Orchestration 四项，对 SpecCode 前端（独立 IDE 外壳）而言是**外壳自建或已有**——CC/Codex 内置不可复用；真正自研且差异化的只有 **Guardrails（内核约束层）**。这直接回应 D1：**无论路线，外壳的 Brain/Tools 都要自建或让 agent 留在外部终端（面板不消费）；Guardrails 内核始终不变**。

### 2.3 基础工具箱对应

| 通用工具 | SpecCode 对应（前端 IDE 外壳自研，不可用 CC/Codex 内置）|
|---|---|
| 文件系统与 Shell | **前端未实现**：文件编辑 = /api/file + Monaco（已有）；Shell 执行 = **待实现** |
| 网页搜索与浏览 | 不涉及（MVP 本地开发工具）|
| 代码执行与沙箱 | **前端未实现，待决策** |
| API 与数据库集成 | 面板调 /api/guard、/api/check、/api/exemptions |
| 代码编辑与版本控制 | 中间栏 Monaco 编辑器（/api/file）+ Git（规约跟项目 git）——**已有** |
| 文档与知识库检索 | **retrieval（YAML 切片，不翻译 markdown——单一真相源）**——已有 |

### 2.4 框架选择启示（D2 前置）

通用框架推荐 LangChain / LangGraph / AutoGen / CrewAI——**这四者都是"自研 loop"工具（对应路线 B）**：

| 框架 | 定位 | 对 SpecCode |
|---|---|---|
| LangChain | 灵活链式编排 | 只在 B 有意义；且 Python/TS sidecar 撕裂 Rust 单核 |
| LangGraph | 状态化图控制（interrupt/checkpoint 强）| 只在 B；人机交互最接近豁免流，但仍 sidecar |
| AutoGen | 多 Agent 对话 | SpecCode 是单 Agent + 架构师裁决，不匹配 |
| CrewAI | 角色驱动协作 | 同上，不匹配 |

**结论**：A/C 路线下这四者都不需要（复用 CC/Codex 即最优"编排框架"）；B 路线下 LangGraph 最相关但 sidecar 是硬伤，优先 Rust 原生 crates / Codex SDK（见 §5）。

## 3. 约束层事件面（Agent 面板要呈现什么）

> 研究结论（子代理①）：约束层事件目前**不经 HTTP**，是 CLI + hooks 生态。已实现的 HTTP API 是**查询型**，可复用；但 hook deny 是写时在 agent 进程内产生的实时事件，**无持久化/推送通道**——这是面板实时性的最大缺口。

### 3.1 教（注入）事件

| 展示项 | 数据来源 | 结构 |
|---|---|---|
| skill 命中（意图→注入） | `routes.yaml`（teach 派生，零 LLM）| `skills.specguard.{description, routes[].pattern}` |
| 规则注入（常驻薄索引） | `rules-thin.yaml` | `modules[]`（边界表）+ `constraints[]`（id/from/to/rule）|
| CLAUDE.md 引导 | `templates/claude-md.md` | `@` 引入薄索引 + skill 指针 + `{{GUARD_QUERY}}` |
| 按需检索切片 | `spec-domain::retrieval` | `{file, module, component, rules[], exemptions[]}`（serialize_slice）|

### 3.2 拦（拦截）事件

- **写中 hook deny**（`specguard-hook.py` → stdout JSON）：`permissionDecision: deny` + reason（含 `rule_id/from/to/from_component/to_component/import/message` 前 5 条 + **组件级豁免命令引导**）
- **写后 pre-commit 硬门禁**：stderr 纯文本阻塞，唯一出口 = 架构师裁决豁免
- 信号分层：结构 DENY = Critical 硬拦；SEMANTIC = Warning 软（reason 留存）

### 3.3 豁免事件（核心闭环）

```
hook deny（含豁免命令引导）
  → Agent/开发者判断合理 → AskUserQuestion 交决定权
  → 架构师批准 → 执行 speccode guard exempt（reason 必填，幂等）
  → 写独立 exemptions.yaml → 重试 Write → hook 尊重豁免放行
```

- 匹配粒度：**组件对（from_comp,to_comp）优先**、模块对兜底（v1.13 防过度授权）
- **缺口**：目前"待批准请求"无持久化实体——只存在于对话流；面板需要 deny 快照 + pending/approved 状态机

### 3.4 可复用 API（面板直接能接）

| API | 返回 | 面板复用点 |
|---|---|---|
| `GET /api/guard?file=` | 文件受约束的 YAML 切片 | "教"检索展示 |
| `POST /api/check` | 违规 + `allow_candidates[]` | 违规总览 + 豁免候选入口 |
| `GET/PUT /api/exemptions` | 豁免列表 / 审批写回 | **豁免审批闭环落点** |
| `POST /api/baseline /rebase` | 基线操作 | 面板基线按钮 |
| baseline events | 违规演化审计轨迹 | 豁免/违规时间线 |

### 3.5 面板落地需补的缺口

1. **实时 deny 事件通道**：hook 加几行 POST 转发到 spec-server（本地 8080）→ SSE 推送面板（A/C 路线共享）
2. **豁免请求状态机**：deny 快照 + pending/approved 实体
3. **提交拦截结构化**：pre-commit 阻塞从纯文本改 JSON
4. **豁免粒度标注**：组件级（精确）vs 模块级（过度授权）UI 区分

## 4. 三实现路线（A / B / C）

> **D1 已定（2026-08-18）**：MVP = **路线 A**——外部编码 Agent（锚定 Claude Code，PRD 3.5 双通道：hooks 拦截 + agent 主动查询接口兜底）+ **Web 治理控制台**。三路线研究作为决策记录保留：
> - **A（外部 agent 跑终端 + Web 控制台）**：面板只消费约束层事件（内核 API），不消费 agent 的 Brain/Tools——✅ **MVP 采用**（能切入市场，不依赖造 IDE）
> - **B（Web 内嵌 agent loop）**：外壳自建 Brain/Tools——不采用（PRD 未设计；造 loop 偏离差异化）
> - **C（Web 编排 CC/Codex 进程）**：不采用（前端用不了 CC/Codex；PRD 锚定外部 agent + hooks，非进程编排）

| 维度 | A 外部宿主 + Web 控制台 | B Web 内嵌 agent loop | C Web 编排 CC/Codex 进程 |
|---|---|---|---|
| 技术可行性 | ★★★★★（hook → POST → SSE 已验证模式）| ★★★（需自研 loop：流式 LLM/tool/多轮/恢复）| ★★★★（CC stream-json / Codex app-server stdio 官方协议）|
| 工作量 | **低** | 高（≈重写半个 agent）| 中（进程 spawn + 协议解析 + Windows 进程管理）|
| 约束层复用 | **100%**（hook 零改动）| 低（hook 被旁路，需重实现 diff→校验→deny 理由）| 高（spawn 进程照常加载 hooks）|
| 与产品定位匹配 | **最高**（LLM 留外部，确定性层裁决）| 冲突（LLM 搬进内核，黑盒边界拉近）| 高 |
| 面板体验 | 只见约束事件 | 全功能 agent 体验 | 全功能 agent 体验 + 约束事件 |
| 风险 | 无新风险，平滑衔接现状 | 高（Windows 工具执行/进程管理；造 agent 违背定位）| 中（协议/进程耦合升级）|

**初步判断：A 起步 → C 演进**（A 与 C 共享同一事件管道，过渡平滑）。B 不建议除非未来明确自研引擎（技术设计 §3.7 远期 IDE 化）。

### 4.1 A 路线机制（事件桥）

```
CC/Codex/Cursor 在项目里跑 agent
  └─ hook 触发（deny/教注入/豁免引导）
       └─ hook 加几行 urllib POST 到 spec-server（本地 8080）
            └─ SSE/WebSocket 推送到右栏 Agent 面板
                 └─ 豁免审批卡 → PUT /api/exemptions 落地 → hook 尊重豁免放行
```

### 4.2 C 路线机制（Web 编排外部进程）

- **下行**：spawn `claude --output-format stream-json --input-format stream-json --verbose`（或 Codex `app-server --stdio` JSON-RPC：`turn/start` → `item/agentMessage/delta` → `turn/completed`）→ 解析事件 → 归一化消息模型 → SSE 推前端
- **上行（审批）**：CC `control_request`（subtype `can_use_tool`/`AskUserQuestion`）→ 回 `control_response`（`{behavior:"allow", updatedInput}` / `{behavior:"deny", message}`）——**与 SpecCode 现有"AskUserQuestion 豁免闭环"直接对上**，面板审批卡 = 渲染 questions + 回 answers
- **Windows 注意**：进程必须 Job Object / 新进程组防孤儿进程与误杀

### 4.3 外壳矩阵（多外壳并行，单内核多外壳）

> **2026-08-18 决策（两个外壳并行）**：外壳是复数个，**IDE 版保留 + 控制台版新设计**，各自独立布局。内核（约束层/服务层/CLI）不变。

| 外壳 | 载体 | 侧重点 | 状态 |
|---|---|---|---|
| **IDE 外壳** | 三栏工作台（现有 Web 实现）→ **Electron 桌面壳** | 开发者日常：文件树 + 多文件编辑 + 画布 + Agent（未来内嵌）| 现有实现保留；**Electron 打包后置**（CC/Codex 模式：web 开发 + Electron 壳）|
| **控制台外壳** | **浏览器 Web 控制台（新设计）** | **规约可视化 + 规约可编辑 + 规约版本化** + 治理（违规/豁免）| 新设计（布局与 IDE 不同，非小改）|
| **IDE 扩展外壳** | VS Code / Theia 扩展面板 | 嵌入已有 IDE | 远期（需插件机制成熟；PRD 锚定 CC CLI hooks）|

**控制台外壳 ≠ IDE 小改**（2026-08-18 用户明确）：
- 侧重点不同 → 布局不同：控制台以**规约可视化画布为核心** + 规约编辑器（YAML）+ **版本化时间线**（git 历史/基线）+ 治理面板（事件/豁免审批）
- 不做开发者向的：文件树浏览 / 多文件编辑 / 终端（那些是 IDE 壳的）
- 架构师向：画布架构编辑（B2-1：rename/delete/move）+ 规约版本管理

**Electron 路线**（2026-08-18 确认）：**学习 CC/Codex 处理办法——在 web 中完成桌面端 UI 与功能开发，再用 Electron 打包**。现有三栏 Web 工作台 = 桌面壳的 UI 先行，Electron 后包（原生窗口/菜单/文件对话框/托盘/自动更新），约束层/服务层不变。

**远期备选：Tauri**（2026-08-18 记录）：Rust + 系统 webview，包体更小、与 SpecCode Rust 后端匹配；**但需要自己开发的东西多**（无 Node 生态/原生模块，IDE 化组件需自研）——远期评估，不阻断 Electron 路线。

## 5. 开源框架评估（降低开发成本）

> 用户提的出发点：降低开发成本可能需要开源框架（如 LangChain / LangGraph）。**关键判断：框架只在 B 路线（自研 agent loop）才相关；A/C 复用现成 loop，加框架反而增成本。**

| 框架 | 语言 | 匹配路线 | 豁免人机交互 | 与 Rust 核心匹配 | 结论 |
|---|---|---|---|---|---|
| **LangGraph** | Python / TS | B | ★★★★★（interrupt 原生暂停/恢复，状态 checkpoint 可持久化）| ✗（需 Python/TS sidecar 服务）| 只有明确做 B 且接受 sidecar 才值得；interrupt 模型与豁免流强匹配 |
| **LangChain** | Python / TS | B（工具函数库）| — | ✗ | 不是 agent 框架本体（LangGraph 才是编排层），单独使用价值低 |
| **AutoGen / CrewAI** | Python | B（多 Agent）| — | ✗ | 多 Agent 协作范式与 SpecCode 单 Agent+架构师裁决不匹配 |
| **Rust 原生 agent crates** | Rust | B | 一般（自实现）| ✓（保持单核）| agentive / agent-rs / yoagent / tiycore / swink-agent，成熟度待实测 |
| **Claude Agent SDK** | TS/Py | B / C | ✓（approvals / user-input 原生）| Claude 专属 | 官方，绑 Claude；约束层虽模型无关，但面板 agent 若绑 Claude 需权衡 |
| **Codex SDK / app-server** | Rust | C | ✓（JSON-RPC turn）| ✓（Rust 原生）| 编排 Codex 的官方通道 |
| **无框架（A/C 复用 CC/Codex loop）** | — | A / C | ✓（stream-json control_response）| ✓（零新依赖）| **最省成本**——"不造 loop"优于"用框架造 loop" |

### 5.1 对"降低开发成本"的回应

- **最省成本的路径不是加框架，而是不造 loop**：A 只需 hook 转发 + SSE + 审批卡（复用现有 /api/exemptions）；C 复用 CC/Codex 的成熟 loop + 官方流式协议
- **LangGraph 的诱惑点**（interrupt 人机交互 + checkpoint 持久化）恰好是豁免审批需要的——但它绑定 Python/TS sidecar，会撕裂 Rust 单核架构；若未来真要自研 loop，**优先评估 Rust 原生 agent crate 或 Codex SDK，而非 LangGraph**
- 结论：**框架选择是路线选择的下游**——先定 A/C/B，再决定是否需要（以及哪种）框架

## 6. Agent 面板 UX 参考（CC/Codex/Cursor 桌面）

### 6.1 任务状态机

- **Thinking → Analyzing → Editing → Running → Waiting for approval → Completed / Failed**（+ transient success/error ~3s 复位）
- 映射到事件：`assistant.thinking` → Thinking；`tool_use` 类型 → Analyzing/Editing/Running；`can_use_tool`/`permission_prompt` → Waiting for approval；`result` → Completed/Failed
- **克制呈现**：单行小圆点 + 状态词（`● Analyzing architecture...`），绝不用大面积 loading（设计稿 §26）

### 6.2 工具执行记录

- **事件化内容块**（非气泡）：每条工具调用 = 薄边框卡片，左侧 ✓/○/✕，工具名 + 一句话摘要，输出可折叠
- **同类合并**：连续 N 次同工具折叠成「N actions」一行（右栏 280-520px，合并必须）
- 密度三态：Verbose（全量）/ Normal（关键动作）/ Summary（只留结果）

### 6.3 对话流

- 内容块 + Markdown + 工具结果 + Code Diff（`marked` + `DOMPurify` 已在项目）
- 代码 diff 内联：对话流内 +/- 语法高亮；架构/规则 diff 在底部面板（§25 Architecture Diff / Code Diff 双形态）
- 系统事件卡：拦截/错误用带色边卡片 + 图标，可展开详情

### 6.4 输入框

- 底部固定：`@` 引用 chip（file/folder/architecture/rule/selection/diff，§29）+ `/` 命令自动补全（/analyze /check /fix /architecture /rules /baseline，§28）

### 6.5 豁免/审批交互（SpecCode 差异化核心）

- **审批卡 = 留在流里的可操作卡**（桌面 UI 相对终端的关键优势：记住已按过的答案）。动作后禁用 + 显示已选动作
- 三模式按钮：**批准 / 拒绝 / 批量**（映射 CC/Codex 的 Approve Once / Approve This Session / Reject）
- **AskUserQuestion 卡**（约束层豁免闭环的入口）：渲染 `questions[]` → 架构师选择 → 回 `answers`——"Agent 不能自豁免、决定权交架构师"的面板实现
- **拦截反馈红卡**：hook deny → 面板显示违规边（rule_id + from→to + 组件 id）+「请求豁免」动作
- 等待审批：状态 pill + OS 通知
- UI 坑规避（Cursor 3.5.33）：固定按钮区 + 动作后禁用 + 防抖

## 7. MVP 定调：豁免审批闭环

**无论最终走 A/C/B，豁免审批闭环都是第一交付物**（它是路线无关的核心价值，且复用现有 /api/exemptions）。

### 7.1 闭环流程（面板版）

```
外部 agent 写代码 → hook deny（含违规详情 + 组件级豁免引导）
  → hook POST 到 spec-server（事件桥，本地 8080）
  → SSE 推送到右栏面板 → 显示拦截反馈红卡 + 「请求豁免」
  → 架构师点批准 → 弹 reason 输入（必填）→ PUT /api/exemptions 落地
  → 面板显示已批准 → 外部 agent 重试 Write → hook 尊重豁免放行
```

### 7.2 需新增的数据/接口

1. **事件桥**：hook 追加 POST 转发（urllib/curl 几行）；spec-server 加事件 ingest + SSE 端点（axum `response::sse` 零新依赖）
2. **豁免请求状态机**：deny 快照实体 `{rule_id, from, to, from_comp, to_comp, import, message, status: pending|approved|rejected, reason, ts}`，服务端内存/落盘
3. **豁免粒度标注**：UI 区分组件级（精确，推荐）/ 模块级（过度授权，警告色）

### 7.3 验证方案

- 后端 curl：事件 ingest POST → SSE 收到；`PUT /api/exemptions` → guard-validate 违规减少
- 前端 /browse 5186：外部 CC 会话触发 deny → 面板红卡出现 → 批准豁免 → 外部 agent 重试放行；无 console 错误
- 回归：CLI 豁免路径、eval、workspace 测试

## 8. 待决策点（讨论后定稿）

| # | 决策点 | 状态 |
|---|---|---|
| D1 | **路线（MVP）**：A 外部 agent + Web 治理控制台（PRD 3.5 双通道：hooks + 查询接口）| ✅ 已定（用户，2026-08-18）|
| D7 | **外壳策略**：**两个外壳并行**——IDE 外壳（现有三栏工作台 → Electron 桌面壳，CC/Codex 模式 web 先行）＋ 控制台外壳（浏览器，新设计：规约可视化/编辑/版本化 + 治理）；IDE 扩展壳远期 | ✅ 已定（用户，2026-08-18）|
| D2 | **框架**：LangGraph/LangChain（sidecar）vs Rust 原生 crates vs 无框架（A/C 复用）| ⏳ 待讨论（框架是 D1 下游）|
| D3 | **MVP 交付物**：豁免审批闭环 | ✅ 已定（用户）|
| D4 | **事件桥实现**：hook POST 转发（推荐）vs hook 落盘 + 轮询 | ⏳ 待讨论 |
| D5 | **面板初始范围**：只豁免闭环 vs 全约束层事件展示 | ⏳ 待讨论 |
| D6 | **agent 宿主**：若走 C，绑 CC / 绑 Codex / 两者都支持 | ⏳ 待讨论 |

## 9. 参考

- Claude Code desktop / headless / hooks / Agent SDK：https://code.claude.com/docs/en/desktop · headless · hooks · agent-sdk/overview · agent-sdk/user-input
- Codex app-server stdio JSON-RPC：https://codex.danielvaughan.com/2026/06/03/codex-app-server-stdio-subprocess-embedding-custom-clients-json-rpc-protocol/ · Codex CLI hooks
- Claude-Code-Agent-Monitor（hook → POST → WS 已验证模式）：https://github.xm233.cn/hoangsonww/Claude-Code-Agent-Monitor
- Cursor 3 Agents Window / CC desktop redesign / Fazm streamed blocks（UX 参考）
- Rust agent crates：agentive / agent-rs / yoagent / tiycore / swink-agent
- 通用 Agent 开发方法论（五步走 × 五大功能 × 工具箱）：用户提供（2026-08-18）
