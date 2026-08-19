---
type: design
---
# SpecCode M3 可视化前端开发

> **状态：已实现（2026-08-18 定稿）**——M3 核心已按视觉设计稿落地（固定三栏 IDE 工作台 + 文件编辑器 + 规约双编辑 + 裁决），下文实现状态与实际代码一致；设计探讨过程保留作决策记录。
>
> 关联：《SpecCode技术设计.md》§5 M3（确认与编辑）、《SpecCode 约束层设计与开发.md》、[CLI 使用文档](SpecCode CLI 使用文档.md)。

---

## 1. 定位与范围

M3 是技术设计 §5 最后一个缺口（**画布确认/修正 + YAML 双编辑 + 保存 + 架构师裁决**）。用户定调：**前端可视化完善 + 非核心功能完善**。

**已定决策**：
- **A1** 左右分栏（画布 + 右 Monaco 编辑器 + 顶部项目打开器）
- **B2** 双向联动（画布架构编辑 → 写规约 → 编辑器/画布同步）
- **B2-1** 画布编辑范围：**重命名 + 删除 + 归属移动**（新增组件/关系编辑留后续）
- **C2** 侧边栏裁决列表（违规 + LOCAL ALLOW 候选逐个裁决）
- **D** 借鉴成熟 IDE（项目 = 目录，"打开项目"式切换，非多根同窗）

**本次不做**：语义规则 LLM 判定、完整豁免管理后台、多用户权限、画布新增组件/关系编辑。

## 2. 现状盘点（探索确认）

| 能力 | 现状 | M3 差距 |
|---|---|---|
| 画布渲染 | Canvas.tsx 完整（节点/边/违规染色/Baseline/Rebase/Regenerate）| 无节点编辑（改名/删除/归属）、无豁免入口 |
| 规约读写 | `/api/spec` GET/PUT **空壳**（不读不写）| 实现读/写 architecture.yaml + hash |
| YAML 编辑 | Editor.tsx 死占位（Monaco 已装未用，App 未挂载）| 接入 Monaco（加载/编辑/保存/冲突）|
| 豁免 | 内核就绪（IR + 过滤 + `load_arch_with_exemptions`），但 `/api/check` 用 `parse_arch_yaml` **不合并豁免** | check 合并豁免 + 豁免 HTTP + 侧边栏裁决 |
| 项目 | API 硬编码 SpecCode | `/api/projects` + 前端"打开项目" |
| `/api/guard` | 空壳 | 实现 retrieval HTTP |
| Regenerate / healthz | 无确认 / 无前端探活 | 非核心 |

## 3. 详细设计

### 3.1 整体布局（固定三栏 IDE 工作台，已实现）

> **最终决策（2026-08-18，视觉设计稿定稿后）**：SpecCode 是 **spec coding 驱动的 SDD 产品**（规约驱动开发）。布局**固定三栏**（按《SpecCode 前端视觉设计稿.md》41 节实现）——左 Explorer / 中 Workspace / 右 Agent，三栏可拖拽调宽（不可 dock 停靠），Explicit 且简单。此前"可拖拽 dock 布局（dockview/flexlayout）"决策已被视觉稿取代。

**实现布局（App.tsx 三栏 Shell）**：

```
┌──────────────────────────────────────────────────────┐
│ 顶栏：SpecCode | 项目切换 select | + Layout ···      │
├──────────┬───────────────────────────────┬───────────┤
│ 左 Explorer│ 中 Workspace                   │ 右 Agent │
│ 19%       │ 顶部 tab：画布 | 文件1 | 文件2 ×│ 20%      │
│ · 项目文件树│ 中部：画布 / Monaco 文件编辑器    │ · 对话面板│
│   (react- │ ═══ 分隔条（可拖拽调高）══════  │           │
│   arborist│ 底部：问题 12 | architecture.yaml | 规约校验 │
│   VS Code │   （默认折叠，仅 tab 栏）        │           │
│   式图标)  │                               │           │
├──────────┴───────────────────────────────┴───────────┤
│ 状态栏：main · ↻ · ✓0 · △0 | UTF-8 · YAML · SpecCode │
└──────────────────────────────────────────────────────┘
```

- **左 Explorer**（VS Code 资源管理器式，固定不可 dock）：项目全文件目录树（react-arborist，虚拟化/缩进/展开/VS Code 图标 + 扩展名着色），点击文件 → 中间栏打开编辑器；**目录默认折叠**
- **中 Workspace**：顶部 tab 栏（**画布** + 文件树打开的文件，多 tab 可关闭 ×）→ 中部渲染（Canvas / Monaco）；底部面板（**问题 / architecture.yaml / 规约校验**）**默认折叠**、点 tab 展开、顶部分隔条**可拖拽调高**（VS Code 式）
- **右 Agent**：对话面板（骨架，Agent 实现为下一步研究）
- 项目切换在顶栏 select（D 决策：一个窗口一个项目，切 = 全 API 重载）

### 3.2 YAML 双编辑 + 画布编辑（B2 双向）

**双向联动**：架构语义编辑（非布局拖拽）在**画布**或**编辑器**任一发生 → 写 `architecture.yaml` → 双向刷新（画布 re-render + 编辑器 reload + check 刷新）。

**后端 `/api/file`（通用任意文件 API，取代 /api/spec 的规约专用读写；画布结构化编辑 → `/api/arch/edit`）**：
- `GET /api/file?path=<abs>&arch_path=` → `{ content, hash, path, name, is_arch }`（path 缺省 = 当前项目 architecture.yaml；路径越界防护）
- `PUT /api/file?path=` → body `{ content, base_hash }` → 写回 + 返回 `{ hash, is_arch }`；**base_hash ≠ 当前 → conflict**（前端弹「覆盖 / 重新加载」）
- `is_arch`（architecture.yaml）保存成功 → 前端触发 `spec-saved` → 画布/规则刷新

**编辑器侧（已实现）**：Monaco 编辑任意文件（扩展名→language 映射）→ Ctrl+S / 保存 → PUT（带 base_hash）→ 成功 → is_arch 时画布刷新。
- 文件树打开的文件 → **中间栏多 tab 编辑器**；`architecture.yaml` → **底部面板专属 tab**（避免重复编辑入口）
- **Monaco 本地化加载**（无 CDN）：`monaco-editor@0.56` + 5 worker（editor/json/css/html/ts）打包本地，`src/monaco.ts` loader 配置（0.56 exports map 已含 `esm/vs` 前缀，worker 导入写 `monaco-editor/editor/editor.worker.js?worker` 不带前缀）
- **Markdown 分栏预览**：`.md` 文件工具栏 编辑/分栏/预览 三态切换，`marked` → `DOMPurify` 消毒 → `.md-preview` GitHub 暗色样式（index.css）

**画布侧（架构编辑，B2-1 已定：重命名 + 删除 + 归属移动）**：

| 编辑 | 操作 | 写 architecture.yaml |
|---|---|---|
| 重命名节点 | 双击节点改名 | component/module name + description |
| 删除组件 | 选中 → Delete | 删 component + 相关 relation/rule + layout |
| 归属移动 | 拖拽组件到另一模块 | component.module_id + layout parent_id |

- 实现：后端 `POST /api/arch/edit`（原 `/api/spec/edit` 迁出，body: 结构化操作 `{rename:{id,new_name}} | {delete:{id}} | {move:{id,target_module}}`）→ 服务端改 architecture.yaml → regen layout → 返回新 layout + yaml。**服务端做结构编辑，前端只发操作**。
- 新增组件、关系编辑留后续（涉及规约结构生成，复杂）。

### 3.3 规则编辑与豁免裁决（右侧可折叠侧边栏）

> **用户决策（2026-08-18）**：豁免裁决本质是**规则（rules）编辑**——规约的规则层（目前主要是架构：GLOBAL DENY / LOCAL ALLOW 豁免候选 / SEMANTIC）在**规约可视化工作台的右侧可折叠侧边栏**统一编辑处理。**Agent 获取豁免裁决编辑许可是通过 AskUserQuestion**（约束层闭环）。

**后端**：
- `/api/check` 改用 `load_arch_with_exemptions`（豁免在规约级生效，与 guard-validate 一致）
- `/api/exemptions`：GET（读 exemptions.yaml，arch 内嵌 + 文件合并）/ PUT（写顶层数组）
- `/api/check` 响应扩展：附 `allow_candidates`（LOCAL ALLOW 豁免候选边列表）
- 规则编辑：复用 `/api/spec`（PUT 写 architecture.yaml 的 rules 层）

**前端规则侧边栏（右侧，可折叠，规约可视化为主时收起）**：
```
┌──────────────┐
│ 规则 (Rules)  │   ← 可折叠侧边栏
├──────────────┤
│ DENY         │  r-g-001 infra→domain      [编辑]
│              │  r-g-002 domain→application [编辑]
│ ALLOW 候选   │  r-l-023 c-3→c-1           [豁免][忽略]
│              │  r-l-024 c-3→c-15          [豁免][忽略]
│ SEMANTIC     │  s-001 ...                 [编辑]
└──────────────┘
```
- **统一编辑**：规则列表（类型 / from→to / 描述）+ 操作（编辑 / 删除 / 新增）
- **豁免裁决**：LOCAL ALLOW 候选 →「豁免」（填 reason → 写 exemptions.yaml）→ 违规消失；架构师手动裁决统一在此侧边栏
- 画布违规仍红显（视觉与侧栏裁决一致）

**Agent 豁免编辑许可（AskUserQuestion）**：
- **Agent 不能自动豁免**——要改豁免时用 **AskUserQuestion 把决定权交给开发者**（约束层 Agent 闭环 v1.12 已有：hook deny 引导 + AskUserQuestion，`speccode guard exempt` 落地）
- 开发者批准 → Agent 执行豁免（写 exemptions.yaml）→ 画布/侧边栏刷新
- 与架构师手动裁决殊途同归（同写 exemptions.yaml）

### 3.4 项目切换（D — 借鉴成熟 IDE）

**IDE 研究结论**：
- VS Code：项目 = 文件夹/工作区；切换 = **Workspaces: Open Recent**（Ctrl+R，模糊搜索 + 钉选）；多根工作区（.code-workspace）存在但 Cursor 支持差、AI 上下文易错
- Claude Code / Codex：cwd = 项目，无多项目切换（终端 cd）
- **共性**：一个窗口一个项目；"打开项目"式切换；不搞同窗多根切换

**SpecCode 落地**：
- **项目 = 含 `.speccode/.architecture/architecture.yaml` 的目录**（SpecCode / test/UnibridgeBackend / test/spring-petclinic-main 等）
- 后端 **`/api/projects`**：扫描 `SpecCode/` + `test/*` 下含 architecture.yaml 的目录 → `[{ name, path, arch_path }]`
- 前端顶部**项目打开器**（类似 IDE Open Recent）：列项目 + 当前高亮 + 切换 → **全 API 重载** + 记忆最近（localStorage）
- **一个窗口一个项目**（切 = 重载）

### 3.5 Agent 对话面板 + 非核心功能完善

**Agent 对话面板（右栏，固定三栏）**：
- **MVP 骨架已实现**：通用 Agent 对话面板（会话消息 + 输入框），右栏固定显示（AgentPanel.tsx）
- **下一步研究（2026-08-18 起）**：Agent 怎么实现——对接约束层（教 / 拦 / 豁免闭环的对话流）、任务状态（Thinking/Analyzing/Editing/Running/Waiting for approval/Completed/Failed）、工具执行记录（✓ 扫描 / ✓ 分析 / ○ 等待确认）、`@` 引用 / `/` 命令输入框
- **后续完善（非 MVP）**：① changes 记录——Agent 改了哪些内容的可视化 diff；② 违规 / 豁免请求 / 检索过程记录（约束层动作留痕）

> **Agent 设计参考（2026-08-18）**：参考 **Cursor** + 吸收 **Claude Code / Codex 桌面端**处理方式：
> - **Cursor**：IDE Agent 模式（自主多步任务 + 逐步确认）、上下文 chip（`@file/@codebase`）、内联 diff
> - **Claude Code / Codex 桌面**：左会话导航 + 中对话 + 右工作区（diff/文件/终端审查）；**任务状态**（Thinking / Analyzing / Editing / Running / Waiting for approval / Completed / Failed）；**工具执行记录**（`✓ 扫描` / `✓ 分析` / `○ 等待确认`）
> - **SpecCode 形态**：内容块 + Markdown + 工具结果 + Code Diff（Claude Code 式），任务状态克制指示（非大 loading），底部输入框（`@` 引用 / `/` 命令）——已按设计稿 §22-§29 实现骨架，细节随 Agent 工作流完善

**非核心功能**：
- `/api/guard` 实现：`retrieval::retrieve` HTTP（文件 → 模块/规则/豁免 YAML 切片，复用 `serialize_slice`）
- Regenerate 确认：Ctrl+R / 按钮 → 确认弹窗（避免误覆盖画布布局）
- healthz 前端探活：加载先探 /healthz，失败即 offline
- baseline events 计数展示（响应已有 events_count）

### 3.6 规约版本化与草稿分离

> **用户决策（2026-08-18）**：MVP 规约**跟项目 git**（版本化天然具备 + 原子性 + 阶段化兼容）；**草稿/生效分离**用前端"确认流程"；**独立规约仓库 = 阶段二**（横向拓展：多规约类型 + 跨项目共享时）；**目录规范化为 `.speccode`**（全小写）。

**版本化方案**：
- **规约跟项目 git**：`.speccode/.architecture/` 在项目仓库内，规约修改与其他代码一起 review/回滚（原子性——一个 commit 对应一个架构决策，豁免 reason 可追溯）
- **草稿/生效分离**（前端确认流程）：
  ```
  编辑器编辑（草稿） → 保存 = 写工作区文件（进 git diff）
                      → 「确认生效」= 提交/批准
                      → 生效规约（Agent/约束层读的是生效版本）
  ```
  - 前端显示「草稿未生效」状态（未保存/未确认的编辑 vs 生效规约）
  - 薄索引（rules-thin）始终派生自生效 architecture.yaml——Agent 不读半成品
- **版本化增强（MVP 内）**：规约审计（git 历史 + 谁改了什么 + 豁免 reason）、baseline diff_events（已有）
- **阶段二预留**：多规约类型（产品/协议）+ 跨项目共享时，规约独立管理（规约存储/服务）自然浮出——现在只需保持规约文件结构 / 加载 API 抽象，不实现

**`.speccode` 重命名**（全小写，M3 前置）：
- 影响面：Rust 路径常量（api/mod.rs / guard-validate 默认 arch / teach / speccode init / baseline 路径）、模板（CLAUDE.md 片段 / SKILL / hook）、部署（c: test / d: 的 .speccode 目录 + 引用）、文档（CLI / 技术设计 / M3）
- 作为 M3 Phase 0（前置重命名，避免 M3 新代码基于旧路径）

### 3.7 IDE 化路线（Electron 壳）

> **2026-08-18 确认**：MVP 后 IDE 化用 **Electron**——有完整 IDE 生态/组件（文件树/编辑器/Tabs/菜单/系统集成现成），**Cursor 等产品也是 Electron 构建**。此前的技术设计 §2.2 已规划「桌面打包（后置）Electron 壳」，此处确认路线并补充依据。

**路线**：
- **MVP（当前）**：本地 Web 服务 + 浏览器（5186）——已验证约束层 + 可视化工作台（M1-M5 核心）
- **IDE 化（后置）**：Electron 壳包当前 Web 应用（Codex 式"单内核、多外壳"）——**内核 + 服务层不变**，浏览器换成 Electron 壳
  - Electron 提供：原生窗口 / 菜单 / Tabs / 文件系统访问 / 系统托盘 + IDE 生态组件（对话框 / 快捷键 / 主题）
  - **Cursor（VS Code fork + Electron）验证了 Electron 承载 AI 编码 IDE 的可行性**
  - 文件树等组件可直接用 Electron 生态（或当前 react-arborist 继续）
- **远期可选**：评估 **Eclipse Theia**（VS Code 扩展 API 完全兼容，3k+ 扩展）/ **Code OSS**——若未来需要 VS Code 扩展生态；否则 Electron 壳 + 自研面板（当前架构）足够

**关键**：IDE 化不改变约束层（内核/服务层/规约）——外壳替换，SpecCode 的核心（规约驱动 + 约束护栏）保持。

## 3.8 控制台外壳设计（浏览器，架构师向）+ 设计重新审视

> **2026-08-18 决策**：外壳复数个并行——**工作台外壳**（IDE，现有三栏 → Electron 桌面壳，已实现）+ **控制台外壳**（浏览器，新设计）。控制台侧重**规约可视化 / 规约可编辑 / 规约版本化 + 治理**，布局与 IDE **不同**（非小改）。见 PRD §5.7。

### 3.8.1 控制台外壳布局（架构师治理形态）

```
┌──────────────────────────────────────────────────────┐
│ 顶栏：项目切换 | 规约状态（版本 · 基线 · 豁免数）       │
├──────────────────────────────────────────────────────┤
│ 主区：规约图（文档节点 + 边，维度分区着色）             │ ← 核心
│       （点击文档节点 → 打开文档/架构图，如文件打开）     │
├────────────────────────┬─────────────────────────────┤
│ 规约编辑器（YAML，Monaco）│ 治理面板：                   │
│   + 版本化时间线          │  · 事件时间线（教注入/拦/豁免）│
│   （git 历史 / 基线 diff）│  · 豁免审批（pending 卡）      │
└────────────────────────┴─────────────────────────────┘
```

- **侧重点差异**：控制台 = 规约（可视化/编辑/版本化/治理），架构师向；工作台 = 文件 + 多文件编辑 + 画布 + Agent，开发者向
- **服务端同套**：/api/canvas + /api/spec + /api/check + /api/exemptions + 事件桥（新）——两壳共用

### 3.8.2 设计重新审视：MVP 完整度差距

> **2026-08-18**：MVP 核心（M1-M5：规约生成/画布/规则校验/护栏/豁免）基本完成。重新审视「设计是否满足完整 MVP 需要」，差距如下：

| MVP 需要 | 当前状态 | 差距 |
|---|---|---|
| 规约可视化 | 画布 ✓（违规红边）| — |
| 规约可编辑 | YAML Monaco ✓ + 画布 rename/delete ✓ | **画布归属移动（move）前端未接线**（/api/arch/edit 已支持）|
| 规约版本化 | 基线 /api/baseline ✓ | **版本化 UI（git 历史/时间线/diff）未实现**——控制台核心 |
| 治理（违规/豁免）| /api/check ✓ + /api/exemptions ✓ + RulesPanel ✓ | **Agent 事件桥 + 豁免审批卡未实现**（两壳共用服务端，MVP 已定 D3）|
| 控制台外壳 | 无 | **需新设计 + 实现**（布局如上）|
| 工作台 Agent 面板 | 骨架 | **治理化改造**（事件时间线 + 审批，替代"对话"骨架）|

**设计重新审视结论**：
- 工作台外壳（IDE）：现有三栏布局满足开发者日常需要 ✓（文件树/多文件编辑/画布/底部面板）
- 控制台外壳：核心差异在**版本化 UI + 治理面板**——这是控制台"架构师治理形态"的立身之本，需投入设计
- 剩余 MVP 工作（按依赖）：
  1. **Agent 事件桥 + 豁免审批闭环**（两壳共用服务端，D3 已定）
  2. **控制台外壳设计定稿 + 实现**（版本化时间线 + 治理面板为特色）
  3. 画布归属移动前端接线（小）
- 远期可选（agent 辅助开发快）：工作台内嵌 Agent（路线 B）、规约库（见下）

## 4. 决策点记录

| # | 决策点 | 状态 |
|---|---|---|
| A | 布局形态 | ✅ **固定三栏**（左 Explorer / 中 Workspace / 右 Agent，可拖拽调宽，视觉设计稿 41 节；dock 布局被视觉稿取代）|
| A-2 | 文件编辑器 | ✅ 文件树 → 中间栏多 tab（Monaco 本地化）；architecture.yaml → 底部专属 tab；底部面板默认折叠 + 可拖拽调高 |
| A-3 | Markdown 预览 | ✅ 编辑/分栏/预览 三态（marked + DOMPurify 消毒）|
| B | 双向联动 | ✅ B2 双向（/api/file is_arch → spec-saved → 画布刷新）|
| B2-1 | 画布编辑范围 | ✅ 重命名 + 删除 + 归属移动（新增/关系留后续；POST /api/arch/edit）|
| C | 豁免交互 | ✅ 规则统一编辑侧边栏（右侧可折叠；LOCAL ALLOW 候选 → 豁免）；Agent 豁免编辑许可走 AskUserQuestion |
| D | 项目列表 | ✅ 借鉴 IDE：/api/projects + "打开项目"式切换（顶栏 select）|
| E | 画布节点编辑 | 并入 B2（B2-1 决定范围）|
| F | 规约版本化 | ✅ 跟项目 git + 草稿/生效分离（独立仓库留阶段二）|
| G | 目录命名 | ✅ 规范化为 `.speccode`（全小写重命名完成）|
| H | 双外壳 | ✅ **工作台外壳**（IDE，现有三栏 → Electron 桌面壳，已实现）+ **控制台外壳**（浏览器，新设计：规约可视化/编辑/版本化 + 治理）；IDE 扩展壳远期 |

## 5. 分阶段执行（决定后）

1. **Phase 1 后端支撑**：/api/spec（读/写/hash）、/api/check 合并豁免 + allow_candidates、/api/exemptions、/api/projects、/api/spec/edit（画布编辑）、/api/guard、resolve_project、路由
2. **Phase 2 前端布局 + 双编辑**：App 集成 dock 布局（dockview：画布 / YAML 编辑器 / Agent 对话 / 豁免裁决视图，可拖拽停靠）、Editor 接入（Monaco + 保存 + 冲突）、画布编辑（重命名/删除/归属）
3. **Phase 3 规则编辑 + 项目切换**：规则侧边栏（DENY/ALLOW 候选/SEMANTIC 统一编辑 + 豁免裁决）、项目打开器、Agent 对话面板
4. **Phase 4 非核心**：/api/guard 入口、Regenerate 确认、healthz
5. **Phase 5 验证 + 文档 + memory + git**

## 6. 验证方案

- 后端 curl：/api/spec GET/PUT + 409 冲突、/api/exemptions GET/PUT → check 违规减少、/api/projects 列项目、/api/spec/edit 重命名/删除/归属 → architecture.yaml + layout 正确
- 前端 /browse 5186：Monaco 编辑保存刷新画布、画布改名/删除/移动组件 → 规约更新 + 编辑器同步、裁决列表豁免 → 违规消失、项目切换显示不同架构、无 console 错误
- 回归：CLI 豁免路径、eval、workspace 测试

## 参考

- IDE 项目切换：VS Code Open Recent / 多根工作区、[Cursor multi-root 讨论](https://forum.cursor.com/t/multi-root-workspaces-and-context/94428)、[Ask Project Manager](https://marketplace.visualstudio.com/items?itemName=ask-bobo.ask-project-manage)、[VSCode 多项目切换教程](https://www.php.cn/faq/2030150.html)
