---
type: design
---
# SpecCode 规约库设计

> **状态：设计稿（2026-08-18）**——研究输出（知识库设计模式 + RAG 取舍 + 版本化方案）+ 设计方案，待讨论定稿（当前不做代码工作）。
>
> 关联：技术设计 §6.1 规约类型适配器、《SpecCode M3 可视化前端开发.md》§3.8 控制台外壳、[memory 规约库](規約库方向)。用户方向：**参考知识库的设计与实践，但规约是结构化 → 知识库实现方式成本更低**。

---

## 1. 定位与目标

> **阶段定位（2026-08-18 用户声明）**：MVP（阶段一）已实现，当前进入**第二阶段——规约推广**。规约库是阶段二的核心机制：让规约从"项目内单份"走向"团队共享 + 多类型 + 版本化"。

**规约库 = 独立于项目之外的规约存储、索引、共享层**——满足**团队共享 + 版本化**需求（2026-08-18 确认：独立于项目之外）。

- 服务**控制台外壳**（架构师向：规约可视化 / 编辑 / 版本化）
- 衔接技术设计 §6.1：规约类型适配器（`/spec` 按 domainType 路由）——规约库是所有规约的**家**
- **规约 = 团队所有开发文档/规定的统称**（六维框架，见 §2）——**六维全收**（S7 ✅）
- **口号：规约库要让 LLM 和人类都能消费**——LLM 走结构化查询（SQLite 索引），**人走可视化图**（节点=规约，边=关联）

**核心判断（研究结论）**：结构化规约（YAML）走**确定性解析 + 薄索引**，**RAG 是过度设计**——chunking 切碎模块/组件/规则边界、embedding 非精确匹配，与规约引用/版本锁定要求的精确性冲突。RAG 只作可选增强（非结构化周边文档），不进规约检索主通道。

## 2. 规约分类（六维框架，2026-08-18 用户补充）

所有开发过程中团队产出的文档和规定统称**规约（spec）**。按**数据特点**（阵营）× **功能维度**划分：

| 阵营 | 功能维度 | 包含内容 | 消费者 |
|---|---|---|---|
| **结构型（确定性）** | 架构类 | 包路径、模块分层、依赖方向（禁止循环依赖）| 硬内核（Hook + CI）|
| **结构型（确定性）** | 运维类 | K8s 资源限制、JVM 参数、日志格式、超时/重试配置 | 硬内核（Hook + CI）|
| **语义型（生成式）** | 产品类 | 用户故事、验收标准（Given-When-Then）、业务目标 | 软 Skill（写前注入）|
| **语义型（生成式）** | 质量类 | 测试场景描述、安全与权限语义约束 | 软 Skill + LLM 辅助校验|
| **语义型（生成式）** | 工程类 | 技术选型理由、代码风格偏好、框架使用约束 | 软 Skill（写前提示）|
| **语义型（生成式）** | 非功能类 | 性能目标（P99 < 200ms）、可维护性预期 | 软 Skill + CI Benchmark|

**对规约库的意义**：
- **六维全收（S7 ✅，2026-08-18）**——第二阶段规约推广，不是架构先行
- **消费路由**：结构型 → 硬内核（确定性检查，Hook + CI）；语义型 → 软 Skill（教/写前注入）+ LLM 辅助校验——映射约束层"教/拦"分流
- **版本化 / 团队管理对所有维度统一且简单**（见 §3.3）——这是规约库的核心价值

## 1.5 设计原则

| 原则 | 内容 |
|---|---|
| **文件系统存储 + 薄索引层** | 规约是文件（git 可版本化），索引从文件确定性重建（Obsidian 模式）|
| **确定性核心 × LLM 黑盒** | 检索/引用解析/版本锁定/规则校验全部确定性，零 LLM |
| **索引可重建** | 索引 = 纯函数（文件系统 → 索引），git 是唯一真源，不承担持久状态 |
| **校验严格** | 解析失败 / 引用悬空 / 版本冲突 → 索引构建失败或显式警告 |
| **沿用 M3 交互范式** | 可视化画布 + 直接编辑（YAML），不引入新交互范式 |

## 3. 核心设计

### 3.1 存储（文件系统 + 整库 git，节点化结构）

> **2026-08-18 用户定稿结构**：规约粒度 = **节点**（每个 module/interface/feature/user story/test case/tech rule 是节点），文件是节点集合；**边集中存 relations/graph.yaml**；索引自动化。

```
.speccode/                          ← 规约库根（团队 git repo，独立于项目；spec install 同步到项目同样结构）
├── specs/                          ← 节点（按功能维度分目录，每个文件一类节点的集合）
│   ├── architecture/
│   │   ├── modules.yaml            # 节点：每个 module 一个条目
│   │   └── interfaces.yaml         # 节点：每个 interface 一个条目
│   ├── product/
│   │   ├── features.yaml           # 节点：Feature
│   │   └── stories.md              # 节点：UserStory (Markdown)
│   ├── testing/
│   │   └── test-cases.feature      # 节点：TestCase (Gherkin)
│   └── standards/
│       └── tech-rules.yaml
├── relations/
│   └── graph.yaml                  # 所有边 (Edges) 的集中存储
└── index/
    └── snapshot.db                 # SQLite 索引，自动化生成，不进 Git
```

- **节点 = 规约**（架构图、文档等），每个节点有稳定 id（供边引用、供 LLM 精确消费）
- **边 = 规约间关联性**，集中存 `relations/graph.yaml`（不是散在各文件）
- **文件格式按类型原生 + 半结构化壳**（外部研究 2026-08-18，OpenSpec/ADR 模式）：
  - **Markdown 文件即规约，git 即版本化**——正文是唯一 source of truth，不灌关系库
  - **命名 header 当主键**（`### Requirement: <名>`）+ **frontmatter 元数据壳**（id/status/related）+ **稳定 ID 体系**（FR-001/ADR-NNN）+ **RFC 2119 强度词** + **GWT 场景骨架**——壳与正文同源共生
- **整库 git**：全量历史/diff/分支/审计零成本；git 是唯一真源，索引/缓存可随时重建

### 3.2 索引层（SQLite，壳 + 核，确定性解析零 LLM）

> **2026-08-18 用户定稿：嵌入式数据库 SQLite**。位置 `.speccode/index/snapshot.db`（本地生成，.gitignore 忽略）；`spec index rebuild` 在 Git commit / 文件变更时自动更新。

> **关键模型：规约 = 稳定 ID + 可判定壳 + 自由核**（《两类规约处理分析》统一范式）——**壳可关系化，核不可（也无需）**。回答"规约是否真的可以结构化"：**能，但只有壳能**。

**数据结构（用户定稿，壳进表、核留原文）**：

| 表 | 内容（壳）| 核（自由正文）|
|---|---|---|
| `nodes` | id / 类型 / 维度 / 名称 / **归属** / **强度(MUST/SHOULD/MAY)** / 优先级 / 路径 / 场景骨架摘要 | 正文留在原文件（YAML description / MD prose），**FTS5 索引正文做搜索** |
| `edges` | from / to / type（relations/graph.yaml）| — |
| `versions` | node_id / version / hash | — |

**作用**：解析文件提取**壳**，构建图索引，加速查询（如**"查询所有受影响的节点"**——反向边遍历）
- 精确字段查询走 **B-tree 索引**（~2ms）；**FTS5 + BM25** 索引正文（搜名字/描述 ~5-10ms）
- **教训：不要整份 YAML/正文存 JSON blob 再查**（FTS 对 blob 退化、bm25 排序退化）
- **图数据库不需要**：关系量级小、schema 已知，SQLite 关系表 + 递归 CTE 够支撑 BFS 遍历
- **索引可重建**：`spec index rebuild` 是纯函数（文件系统 → snapshot.db），git 唯一真源，索引不承担持久状态

**壳 + 核的分工（消费方视角）**：
- **LLM**：查 SQLite 壳（精确导航/过滤/影响面）→ 命中节点 → 读原文（核）理解语义
- **人**：画布图看节点（壳着色/分组）→ 点开看正文（核）
- **结构型规约**（架构/运维）：壳厚（from/to/rule），核薄——确定性检查吃壳
- **语义型规约**（产品/质量/工程/非功能）：壳薄（ID/强度/场景骨架），核厚——教/LLM 吃核，壳管寻址/版本/归属

### 3.3 版本化与团队管理（核心：简单）

> **痛点（用户，2026-08-18）**：开发者认可 spec coding 可靠性、本身有写规约习惯、多数有"先规约后 Agent 任务"流程——但**核心问题是规约不好处理版本**。对软件开发而言，多一份规约 = 额外维护一个规约库。**规约库的版本化与团队管理控制必须简单**，否则团队不采用。
>
> **设计原则：规约库的维护 = git + PR，和代码一样，零额外学习成本。**

**版本化（三层组合，全部自动化，开发者不手动碰）**：

| 层 | 机制 | 谁维护 |
|---|---|---|
| **整库 git** | 规约库一个 git repo——历史/diff/分支/审计零成本 | 开发者 git 常规操作（已会）|
| **每规约 `version: semver`** | 规约内嵌版本 + **git tag 发布**（`v3.1`）| `speccode spec publish` 自动打 tag |
| **项目侧 lockfile** | `.speccode/spec.lock.json`：`{ name, version, sha256 }` | **`speccode spec install` 自动写**（像 `npm install` 自动写 package-lock.json，开发者不碰）|

**团队管理控制**（复用团队既有流程，不引入新体系）：
- **共享**：规约库 = 团队 git 仓库（多人拉取/推送）
- **权限**：git 仓库权限（谁能改规约，复用团队代码权限）
- **评审**：规约变更走 **PR review**（和代码评审一样）——规约是代码化的，天然可 diff/评审
- **审计**：git history + commit 消息（谁改了哪个规约、为什么）

**演进规则（ADR 原则）**：
- 规约 A 变更 → `spec publish` 发新版本（3.0 → 3.1）→ **旧版本不可变**（已接受规约不编辑，只新增版本/废弃旧版）
- 项目 B 升级 → 改引用范围 + `spec install`（`^3.0` → 锁 `3.1`）→ lockfile 更新
- CI 用 `--frozen` 校验漂移（lockfile hash ≠ 规约当前 → 告警，类似 `npm ci`）

**关键简化闭环**：
```
开发者提交规约 = git add/commit/PR/tag（和提交代码一样）
项目消费规约   = speccode spec install（自动 lockfile，零手动维护）
团队管理       = git 权限 + PR review（复用既有流程）
```

### 3.4 跨项目引用 + 接入方式（CLI spec install + IDE 一键同步）

```
# 项目 C 的规约引用声明
refs:
  - spec: architecture/unibridge
    version: ^3.0          # 声明范围
```
```
# 项目 C 的 spec.lock.json（spec install 自动写，开发者不手动碰）
{ "architecture/unibridge": { "version": "3.1.2", "sha256": "ab12..." } }
```

- 引用解析：声明范围 → lockfile 锁定精确版本 + hash → **同步副本到项目 `.speccode/specs/`** → 消费方（guard-validate/检索/画布）读项目本地副本（走现有 `.speccode/` 路径，零改动、可离线、行为锁定）
- **引用不内联（OpenSpec Stores 模式，外部研究 2026-08-18）**：跨规约引用以「ID + 一行摘要」索引进上下文，**不内联整份内容**（OpenSpec 50KB 预算）；`spec doctor` 做引用健康检查（引用是否还存在/可解析）

**接入双入口（2026-08-18 用户确认）**：

| 入口 | 触发 | 做同一件事 |
|---|---|---|
| **CLI** | `speccode spec install` | 解析 refs → 写 lockfile → 同步副本 |
| **IDE 一键同步** | 控制台/工作台「规约同步」按钮 → `POST /api/spec-library/sync` | 同一后端逻辑，UI 化 |

- CLI 与 IDE 共享**同一后端**（`spec-library` 模块）：IDE 按钮 = 调后端 sync API，后端复用 install 逻辑
- 同步后 IDE 提示：规约副本已更新 + 版本 diff（结构化语义 diff）——开发者可决定是否接受新版本
- 消费方（guard-validate/检索/画布）只读锁定版本，不漂移

### 3.5 控制台外壳集成（可视化）

- **规约可视化**：画布渲染任意规约（复用现有 Canvas + `/api/layout` 翻译）
- **版本化时间线**：**结构化语义 diff**（字段级：哪个模块/组件/规则 ADDED/MODIFIED/REMOVED），而非行级文本 diff（参考 openapi-changes / OpenSpec Pro Time-Travel）
- **跨规约导航**：薄索引支撑"规约 → 引用 → 被谁引用"的跳转（Obsidian 三层链接：结构/语义/溯源）
- **治理**：事件桥 + 豁免审批（两壳共用服务端，M3 §3.8 已定）

### 3.6 规约库可视化图（S6：节点 = 规约，边 = 关联）

> **2026-08-18 用户定稿（S6）**：规约库和架构规约一样，支持**可视化图**——**节点 = 规约**（架构图、文档等），**边 = 规约间关联性**。为满足"LLM 和人类都能消费规约库"口号，可视化图是**人的消费面**（LLM 走 SQLite 结构化查询）。用户评估实现难度大，若不达预期考虑图以外实现（见下）。

**图模型**：
- **节点**：所有规约文件的节点集合（modules / interfaces / features / stories / test-cases / tech-rules…）= SQLite `nodes` 表
- **边**：`relations/graph.yaml` 集中定义的关联（依赖 / 引用 / 实现 / 影响…）= SQLite `edges` 表
- **渲染**：复用控制台画布（React Flow），节点按「维度 × 阵营」分组/着色

**数据流**：
```
specs/ 文件 → 确定性解析 → SQLite nodes
relations/graph.yaml → 确定性解析 → SQLite edges
→ GET /api/spec-library/graph → 控制台画布渲染
→ 点节点 → 详情 + 反向边（谁影响我 / 我影响谁）
```

**难度评估（诚实）**：
- 解析：YAML / Markdown / Gherkin 三类格式 → 节点提取（结构化 YAML 易；**Markdown stories 需 frontmatter 结构化**才可提取）
- **节点 id 稳定方案**（跨类型统一，供边引用）
- 边语义定义（关联类型枚举，`graph.yaml` schema）
- 规模（节点数 vs 画布性能，需虚拟化）
- **降级方案（图以外）**：若图实现不达预期——用**列表/层级导航 + 关联面板**（节点列表 + 点选看影响面，不画图）；可视化图作为渐进增强，**不影响规约库本体功能**

**消费**：
- 人：画布可视化图（全局视图）+ 点节点看影响面（反向边遍历）
- LLM：SQLite 结构化查询（精确、确定性）

### 3.6.1 两级图（文档层 + 条目层，2026-08-19 用户定稿）

> **粒度结合**：文档 = **写作/维护单位**（人类按文档写规约），条目 = **检索/关系单位**（精确引用）。两级图 = 容器-内容层级，不是二选一。

```
文档层（粗，默认视图）           条目层（细，聚焦视图）
 文档A ──(聚合边)── 文档B         条目A1 ──(细边)── 条目B2
   │  ↑ containment                 │
   └─ 条目 A1, A2 ─────────────────┘
```

- **维护**：写文档（粗，人类习惯）；**关系推导**：条目边自动推导 → **聚合**到文档层（"文档 A/B 有关联，因内部条目互相引用"，边标计数）
- **检索**：条目层精确命中；导航用文档层
- **同文档联系**：条目推导时，同文档条目 = 天然内聚（containment），跨文档条目边 = 显式引用

**复合情况（架构图，2026-08-19 画布改造定稿）**：**控制台主画布显示规约图，不再显示架构图**——架构图 = 架构维度文档节点的"内容"，**像代码文件一样打开**（点击规约图文档节点 → 打开该文档，架构文档则打开架构图画布渲染）。即：规约图是主视图，架构图/文档是"打开的文件"（复用工作台的文件打开模式）。layout 格式是否调整待定。

**可视化布局（防边交叉三板斧）**：
1. **维度分区容器**：按六维 type 分区布局（architecture 区 / product 区…），跨维度边少（同维内聚），主要边在区内 → 大幅减少交叉
2. **聚合边计数**：N 条条目边 → 1 条文档边 + 计数（"12 条引用"），图不爆炸
3. **聚焦展开**：默认看文档层（几十节点），需要时下钻条目层（局部），不看全图

**边来源（自动推导 + 人工修正，git 权限控制）**：
- **自动推导**（适配新旧项目）：refs 引用字段 / 命名与归属 / 跨文档交叉引用 / 派生链（product → quality → architecture）
- **人工修正**：`graph.yaml` 允许改（**git 权限 + PR review**——没 git 权限推不了，复用团队流程），改自动推导的错误
- 新规约由人工/Agent 写 → 算法自动推导引用关系

### 3.7 转换：现有规约（原始数据）→ 规约格式

> **2026-08-18 用户方向（阶段二关键）**：如何将现有规约（已有文档/规定/规范，原始数据）转化为我们制定的规约格式。参考 OpenSpec / spec-kit 深读（本地源码，2026-08-19）。

> **深读结论（2026-08-19）**：OpenSpec / spec-kit 都**不做解析式转换**（无"从现有文档解析出规约"的命令）——都是 LLM 生成式模板；OpenSpec 明确拒绝 bulk 文档转换（"会产出大而旧、没人信任的 spec"），现有文档只作 LLM 上下文。**但 OpenSpec 的壳（命名 header 主键 + 强度词 + 场景骨架 + delta）是 100% 确定性可判定的**；spec-kit 的 FR/SC/US/AC ID 只是模板文本，无程序解析（质量全靠 LLM 自觉）。**SpecCode 取 OpenSpec 的确定性壳 + 双入口转换**。

**转化流程（双入口：确定性解析壳 + LLM 生成核，语义不丢）**：

```
原始数据（PRD/规范/README/接口文档…）
  → ① 分类            判断维度（架构/运维/产品/…）+ 阵营（结构/语义）
  → ② 解析壳（确定性）  抓可判定骨架：章节 / 命名 header 主键 / 场景(GWT) / ID
                       ——标记语法 + 关键词正则（复制 OpenSpec requirement-blocks.ts 模式）
  → ③ 补核（LLM）      从原文提炼自由正文 / 补场景文本（生成式模板填占位符）
  → ④ 确定性校验 gate  壳 schema 合法：ID 唯一、强度词 \b(SHALL|MUST)\b、
                      场景必须存在、引用完整、场景不丢失（OpenSpec findMissingCurrentScenarios）
                      ——validate 输出可操作修复建议 → "LLM 生成→校验→修复→重生成"收敛循环
  → ⑤ 保留核           正文/描述原文保留（rationale 决策依据）
  → 规约格式           壳（可寻址/可版本/可校验）+ 核（自由正文）
```

**冷启动策略（OpenSpec 启示）**：现有文档库导入 **不做 bulk 转换**——解析出壳后作为一次 **"ADDED 批量导入"**，后续变更走增量 delta（保留演进 + 冲突检测，防"大而旧的没人信任的 spec"）。

### 3.8 检索（混合检索：壳精确 + grep 关键词，无向量召回）

> **2026-08-19 用户定稿方向**：学习 RAG 建立知识库的**结构化部分**（确定性壳薄索引），完整内容 100% 保留；**模糊检索不用 RAG 向量召回**（已被证实不可靠），改用 **Agent grep/ripgrep 确定性关键词检索**。

**为什么不用 RAG 向量召回（关键）**：
- 向量召回模糊、损失内容，且 **agent 看到召回 chunk 会"误以为已获取足够知识"** → 幻觉性自满
- grep 确定性：agent 控制关键词，**清楚搜了什么、找到什么** → 无虚假完整感
- Anthropic agent 最佳实践：agent 搜索用 grep/ripgrep，不用 embedding（本地 OpenSpec/spec-kit 也验证：壳可确定性解析，无需向量）

**检索三通道（确定性，零模型）**：

| 通道 | 场景 | 机制 |
|---|---|---|
| **精确壳查询** | "模块 X 依赖谁" / "哪个规约版本" / 可视化图查询 | SQLite B-tree 壳查询（后端 API，确定性）|
| **词法检索** | "认证相关的约束"（模糊词）| **SQLite FTS5/BM25**（正文 + 壳文本，词形归一 + 相关性排序）——grep 与 RAG 之间的免费中间地带，零模型 |
| **Agent grep** | agent 精确控制关键词 | **Agent grep/ripgrep** 同步到项目 `.speccode/specs/` 的完整规约文件 |

**＋ 术语发现**：壳索引（nodes 表名称/ID/描述）帮 agent 找词 → 再 grep/FTS5（缓解"不知道关键词"）

**包体积决策（2026-08-19 用户判断）**：**不引入 RAG/embedding**——本地 embedding 模型 ~100MB-1GB + 向量库，对"轻量可靠"定位是显著负担（技术人员对包大小敏感）；FTS5 是 SQLite 内置零体积，覆盖 grep 的词法模糊缺陷。真正的语义模糊（无共同词）在受控语料规约库很少见，靠 **agentic 检索**（agent 浏览索引 + 迭代 grep/FTS5）解决。RAG 降级为远期可选（仅当服务非结构化周边文档且接受包体积）。

**关键协同**：规约同步副本（`spec install` → 项目 `.speccode/specs/`）让**外部 Agent 天然可 grep**——无需新增机制、不需要 RAG；内嵌 Agent 同理（文件系统访问）。壳薄索引（SQLite）服务控制台 UI/精确查询/图，Agent 直接 grep 完整文件。

**grep 导航辅助（缓解"不知道关键词"）**：Agent 先 grep 壳索引（节点名/ID/术语）**发现关键词**，再 grep 内容——壳索引提供术语发现（对齐 RAG 的"模糊召回"能力，但确定性）。

**适用边界**：
- **规约库**（术语明确的受控语料）→ grep 足够且更符合"确定性核心"哲学，成本可控
- **非结构化周边文档**（会议纪要等）→ RAG 作为**可选增强**（不进主通道，检索结果仍需回指壳节点校验）

**其他经典 Agent 项目参考（仅 spec coding 场景，Agent 开发后置）**：Cline / Aider / OpenHands 等均用 grep/find/tree-sitter 确定性搜索而非 RAG 向量召回——印证本设计。

**LLM 提取壳 vs 确定性校验的分工（外部研究结论，2026-08-18）**：

| 步骤 | 归属 | 理由 |
|---|---|---|
| 识别语义实体（"这是需求还是设计说明"）| **LLM** | 语义判定无确定性算法 |
| 分配稳定 ID / 判定强度词 / 归属维度 | **LLM** | 需理解上下文 |
| 抽 GIVEN/WHEN/THEN 场景、EARS 句式重写（"system SHALL…"）| **LLM** | 句式转换是语义变换 |
| 壳 schema 校验 / ID 唯一 / 引用完整 / 格式规范化 | **确定性** | Zod/JSON Schema/脚本即可 |

**原则（§1.5.2 + 外部验证）**：
- **确定性 linter 管壳的"身份/归属/演化/合法"；LLM 管"真值/对齐"**——两轨独立互不替代
- **模板脚手架**：新规约从模板开始（spec-kit `spec-template.md`、OpenSpec，约束 LLM 产出）
- **半结构化**：语义规约不强行全关系化——**frontmatter/命名 header 壳 + Markdown 自由核**（OpenSpec `### Requirement:` 当主键、MADR frontmatter、ADR-NNN 编号）
- **防语义丢失（成熟做法）**：① 纯散文输入 → 缺口显式落 `open_questions[]`（bmad-spec）② **base 指纹 SHA-256** 防并行覆盖丢场景（OpenSpec 修复方案）③ **rationale 保留**决策依据（Samospec decisions.md）④ `--validate` 二次 LLM 补漏（prd-creator）

**现成转换工具先例**：Specular（`specular spec generate --in PRD.md --out spec.yaml`）、bmad-spec（任意输入 → SPEC.md 五字段核 + CAP-N ID）、prd-creator（分层 LLM + validate）

**转换工具形态**（待 P5 细化）：`speccode spec convert <file>`（LLM 提取壳 + 确定性校验 + 产出规约格式），或 IDE 内"文档→规约"向导。

### 3.9 语义一致性维护（同指 + 冲突统一管线，2026-08-19 用户定稿）

> **统一认知**：同指、兼容、冲突是**同一个谱系**（"两个高相似条目之间的关系"）的三个状态——同指（说同一件事）← 兼容/互补（同主题不同方面）→ 冲突（同域但矛盾）。**一条管线处理，只冲突对走 LLM/人类**。

```
全部条目对
  → ① 候选对生成（算法，确定性）
       相似度预筛（同域 + 共享实体/关键词，FTS5/壳）→ 只保留高相似对
  → ② 一致性分析（算法，确定性）
       语义距离度：相似度得分（核：正文）
       矛盾信号检测：壳信号（强度词相反 / 数值不同 / MUST vs MUST NOT / 方向相反 / 枚举不同）
  → ③ 谱系分类（一致性度 = f(相似度, 矛盾信号)）
       高相似 + 零矛盾  → 同指      → 进别名表（零成本）
       中高相似 + 零矛盾 → 兼容/互补 → 忽略（或低优先级提示）
       高相似 + 矛盾信号 → 冲突      → 进裁决队列
  → ④ 冲突裁决（只有冲突对，LLM 辅助 + 人类）
       真冲突 → 判定定稿 → 记录决策(rationale) → 更新规约
```

**同指别名表**：记录"两个条目说同一件事"（如 `FR-010 账号认证` = `FR-001 用户登录`）。检索命中条目 → **展开别名集合**（同指条目也召回，避免遗漏）；影响面合并。**图不画同指边**（不污染图），只在检索/影响面时展开。

**矛盾信号检测（壳给算法判冲突的能力）**：

| 矛盾信号（壳，确定性）| 例子 |
|---|---|
| 数值/阈值不同 | "超时 MUST < 5 分钟" vs "MUST < 2 分钟" |
| 强度词方向相反 | "MUST 支持邮箱登录" vs "MUST NOT 支持" |
| 枚举/取值集合不同 | "状态码 {200,404}" vs "{200,500}" |
| 同域关键约束冲突 | "数据 MUST 存本地" vs "数据 MUST 存云" |

**成本结构**：算法预筛（免费）→ 高相似对（少）→ 同指/兼容在算法层消化（零 LLM）→ **LLM 只碰"疑似冲突"候选**（一小撮）→ 人类只审 LLM 不确定的。

**定稿追溯（解决"文档修改时间不到条目"）**：规约变更走 **delta/变更提案**（ADDED/MODIFIED/REMOVED，记录改了哪个条目 + 何时 + 为何，OpenSpec delta 模式）——条目级历史/定稿时间有了，不靠文档修改时间。裁决结果记录 rationale（决策依据）。

> **⚠️ delta 边界声明（2026-08-19 用户）**：delta 定稿追溯**只对在 SpecCode 中上传后的变更**生效（新增/修改/裁决的条目）。**一次性导入旧项目规约（冷启动）时失效**——所有条目导入时间相同，无 delta 历史，**无法靠时间判定哪个是后来定稿**。冷启动处理：旧规约导入时做一次性人工/LLM 一致性审查（建初始基线，冲突靠"当前意图"裁决而非时间），之后的新变更才开始积累 delta。

**与壳+核模型的呼应**：相似度（核：正文）→ FTS5/关键词确定性；矛盾信号（壳：强度词/数值/枚举）→ 结构化解析确定性——①-③全确定性，只有④碰 LLM（又一次"确定性核心 × LLM 黑盒"边界切分）。

## 4. 决策点

| # | 决策点 | 状态 |
|---|---|---|
| S1 | **存储位置**：**独立于项目之外**（团队 git 仓库，同时满足共享 + 版本化）| ✅ 用户确认（2026-08-18）|
| S2 | **版本化**：三层组合（整库 git + 每规约 semver/tag + 项目 lockfile），**全部自动化开发者不手动碰** | ✅ 方向确认，待实现细化 |
| S3 | **薄索引实现**：**SQLite（rusqlite + FTS5）**——用户定稿嵌入式数据库（§3.2/§5.3）| ✅ 用户定稿（2026-08-18）|
| S4 | **RAG**：不进规约检索主通道；可选增强（非结构化周边文档）| ✅ 研究结论 |
| S5 | **与项目 `.speccode/` 关系**：**同步副本**到项目 `.speccode/specs/`（走现有路径零改动）+ 双入口（CLI `spec install` + IDE 一键同步按钮）| ✅ 用户确认（2026-08-18）|
| S6 | **规约库可视化图**：节点 = 规约，边 = 关联（集中 graph.yaml）；难度大，降级方案 = 列表/层级导航 + 关联面板 | ✅ 用户定稿（2026-08-18），降级预案保留 |
| S7 | **六维覆盖**：**六维全收**（架构/运维/产品/质量/工程/非功能）——当前是第二阶段（MVP 已完成，规约推广）| ✅ 用户定稿（2026-08-18）|
| S8 | **团队管理**：沿用代码库方式——git 权限 + PR review，**与代码库隔离**（GitHub 另建仓库或分支管理）| ✅ 用户定稿（2026-08-18）|
| S9 | **检索方式**：**三通道确定性（零模型）**——壳精确（SQLite B-tree）+ 词法（FTS5/BM25，零体积补 grep 模糊缺陷）+ Agent grep；**不引入 RAG/embedding**（包体积 ~100MB+ 违背轻量定位）；语义模糊靠 agentic 检索；RAG 仅远期可选（非结构化周边文档）| ✅ 用户定稿（2026-08-19）|
| S10 | **语义一致性**：同指/兼容/冲突统一管线——算法预筛（相似度 + 壳矛盾信号）→ 同指进别名表 / 冲突进裁决队列（LLM + 人类，只审冲突对）；delta 定稿追溯 | ✅ 用户定稿（2026-08-19）|
| S11 | **两级图**：文档层（维护单位，默认视图）+ 条目层（检索单位，聚焦下钻）；维度分区 + 聚合边计数防交叉；边自动推导 + git 权限人工修正 | ✅ 用户定稿（2026-08-19）|

## 5. 技术实现（2026-08-19 补充，概念 → 工程）

> **针对"设计偏概念、缺技术实现"的补充**：本节给技术栈、模块、schema、API/CLI 契约——可据此直接开工。

### 5.1 技术栈

| 层 | 选型 | 理由 |
|---|---|---|
| 规约库核心 | **Rust 新 crate `crates/spec-library`** | 与约束层（spec-domain/spec-server）同语言，复用确定性生态 |
| SQLite | **rusqlite**（同步 + FTS5 内置）| 零外部服务、支持 FTS5/BM25 |
| 版本 | semver crate + git（`git2` 或 CLI）| 三层版本化 |
| 前端 | 控制台外壳 React + 现有画布（React Flow）| 复用 §3.6 |
| LLM（转换补核）| 复用 spec-algo-llm 的 client | 不新起模型 |

### 5.2 模块划分（crates/spec-library/src）

```
lib.rs            # 对外 API（供 spec-server 挂载）
model.rs          # SpecNode / SpecEdge / SpecVersion 数据模型
parser/           # 节点解析器（壳提取，确定性）
  yaml.rs         #   结构化 YAML（architecture/operations/standards）
  markdown.rs     #   语义 Markdown（product stories：frontmatter + 命名 header 主键 + GWT）
  gherkin.rs      #   test-cases.feature
graph.rs          # relations/graph.yaml → edges
index.rs          # SQLite 索引（nodes/edges/versions + FTS5）
validate.rs       # 壳校验（ID 唯一 / 强度词 / 引用完整 / 场景不丢）
version.rs        # semver + lockfile + publish
install.rs        # spec install（refs 解析 → lockfile → 同步副本）
api.rs            # axum handler（供 spec-server 路由）
```

### 5.3 SQLite schema（DDL）

```sql
CREATE TABLE nodes (
  id        TEXT PRIMARY KEY,     -- 稳定 ID（ARCH-001 / FR-001 / module:unibridge:core）
  kind      TEXT NOT NULL,        -- module/interface/feature/story/test_case/tech_rule
  dimension TEXT NOT NULL,        -- architecture/operations/product/quality/engineering/nonfunctional
  name      TEXT NOT NULL,
  path      TEXT NOT NULL,        -- 源文件相对路径
  status    TEXT DEFAULT 'active',-- draft/active/deprecated
  strength  TEXT,                 -- MUST/SHOULD/MAY（语义型）
  priority  TEXT,                 -- P1/P2/P3
  parent    TEXT,                 -- 文档/容器节点 id（两级图 containment）
  summary   TEXT                  -- 场景骨架/描述摘要（壳）
);
CREATE TABLE aliases (           -- 同指条目（语义一致性 §3.9）
  entry_id TEXT NOT NULL REFERENCES nodes(id),   -- 被别名条目
  alias_of TEXT NOT NULL REFERENCES nodes(id),   -- 同指目标条目
  confidence REAL,                               -- 检测置信度（算法/LLM）
  reason   TEXT,                                 -- 依据/人工说明
  PRIMARY KEY(entry_id, alias_of)
);
CREATE TABLE conflicts (         -- 语义冲突队列（§3.9）
  id        INTEGER PRIMARY KEY AUTOINCREMENT,
  entry_a   TEXT NOT NULL REFERENCES nodes(id),
  entry_b   TEXT NOT NULL REFERENCES nodes(id),
  status    TEXT DEFAULT 'pending',  -- pending/resolved/dismissed
  signal    TEXT,                    -- 矛盾信号类型（数值/强度/枚举/方向）
  verdict   TEXT,                    -- 定稿条目/决策
  rationale TEXT                     -- 决策依据
);
CREATE TABLE edges (
  id      INTEGER PRIMARY KEY AUTOINCREMENT,
  from_id TEXT NOT NULL REFERENCES nodes(id),
  to_id   TEXT NOT NULL REFERENCES nodes(id),
  type    TEXT NOT NULL,          -- depends_on/references/implements/related
  source  TEXT,                   -- relations/graph.yaml 来源
  UNIQUE(from_id, to_id, type)
);
CREATE TABLE versions (          -- 文档级版本快照（§3.3，每规约 semver）
  doc_id    TEXT NOT NULL REFERENCES nodes(id),  -- 文档节点 id
  version   TEXT NOT NULL,       -- semver（文档级，引用锁定单位）
  snapshot  TEXT NOT NULL,       -- 该版本下节点内容 hash 快照（JSON: node_id→hash，供语义 diff）
  updated_at TEXT NOT NULL,
  PRIMARY KEY(doc_id, version)
);
CREATE TABLE deltas (            -- 条目级变更记录（§3.9 定稿追溯，冷启动导入除外）
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  node_id      TEXT NOT NULL REFERENCES nodes(id),
  op           TEXT NOT NULL,    -- ADDED/MODIFIED/REMOVED
  at           TEXT NOT NULL,    -- 时间
  reason       TEXT,             -- 为何（rationale，决策依据）
  content_hash TEXT              -- 变更后内容 hash
);
CREATE VIRTUAL TABLE nodes_fts USING fts5(name, summary, content='nodes');  -- 词法检索
```

### 5.4 文件格式约定（壳提取规则）

| 文件 | 壳提取（确定性）| 核（保留原文）|
|---|---|---|
| `modules.yaml` / `interfaces.yaml` / `tech-rules.yaml` | 每条目 id/kind/dimension/strength/priority | description 原文 |
| `stories.md`（语义）| **frontmatter**（id/status/related）+ **命名 header 主键**（`### Requirement: <name>`）+ **GWT 场景骨架** | 正文 prose |
| `test-cases.feature` | Gherkin Feature/Scenario（原生）| 步骤原文 |
| `relations/graph.yaml` | `edges: [{from, to, type}]` | reason 可选 |

### 5.5 API 契约（spec-server 新增路由）

```
GET  /api/spec-library/nodes?dimension=&kind=&q=   # 节点查询（壳精确 + FTS5 词法）
GET  /api/spec-library/nodes/{id}                  # 节点详情（含正文全文）
GET  /api/spec-library/graph                       # 图数据（nodes+edges，画布）
POST /api/spec-library/sync                        # IDE 一键同步（= spec install）
POST /api/spec-library/index/rebuild               # 重建索引
GET  /api/spec-library/versions/{id}               # 版本历史
GET  /api/spec-library/refs/{id}                   # 影响面（反向边）
```

### 5.6 CLI 命令（speccode 子命令 → spec-library bin）

```
speccode spec init            # 初始化规约库骨架（幂等）
speccode spec index rebuild   # 重建索引（git commit / 文件变更时自动触发）
speccode spec validate        # 壳校验（确定性）
speccode spec install         # 项目同步副本 + lockfile（--frozen 漂移校验）
speccode spec publish         # 发布版本（semver + git tag）
speccode spec convert <file>  # 文档 → 规约格式（LLM 提取壳 + 确定性校验）
```

## 6. 开发规划（2026-08-19，可执行里程碑）

> 单人 + agent 辅助，节奏与 MVP 一致。每阶段有明确交付物与验证，依赖顺序 P1→P5。

### P1 规约库骨架（~3-4 天）

| 任务 | 交付 |
|---|---|
| 创建 `crates/spec-library` + model.rs | 数据模型 |
| YAML 解析器（架构/运维/标准）+ graph.yaml → edges | 壳提取 |
| SQLite 索引（rusqlite + FTS5，nodes/edges/versions）| 薄索引 |
| `spec init` + `spec index rebuild` | CLI 骨架 |
| `/api/spec-library/nodes` + `graph` | 检索 + 图 API |

**验证**：样例规约库（2-3 维度）→ 建索引 → 节点/边查询命中 + 图数据正确 + FTS5 词法检索。

### P2 版本与同步（~3-4 天）

| 任务 | 交付 |
|---|---|
| semver 解析 + `spec publish`（git tag）| 版本发布 |
| `spec install`（refs → lockfile → 同步副本到项目 `.speccode/specs/`）| 接入 |
| `POST /api/spec-library/sync`（IDE 一键同步，同一后端）| 双入口 |
| `--frozen` 漂移校验 | 防漂移 |

**验证**：项目声明 refs → install → 副本 + lockfile；规约库升级 → --frozen 告警；IDE 按钮同步成功。

### P3 控制台可视化（~4-5 天）

| 任务 | 交付 |
|---|---|
| **两级图画布**（React Flow：文档层默认视图 + 条目层聚焦下钻，维度分区 + 聚合边计数）| 可视化图（§3.6.1）|
| 节点详情 + 影响面（反向边遍历）| 导航 |
| 版本化时间线（结构化语义 diff，基于 versions 快照 + deltas）| 版本视图 |

**验证**：控制台渲染两级图（文档层聚合 + 下钻条目层）+ 点节点看影响面 + 版本 diff（字段级）。

### P4 语义规约 + 转换 + 一致性（~5-6 天）

| 任务 | 交付 |
|---|---|
| Markdown/Gherkin 解析器（frontmatter + 命名 header + GWT）| 语义壳提取 |
| `spec validate`（确定性：ID 唯一/强度词/引用完整/场景不丢）| 校验 |
| `spec convert`（LLM 提取壳 + 确定性校验 + 防语义丢失）| 文档转换 |
| **语义一致性管线**：候选对生成 + 壳矛盾信号检测 + 谱系分类（同指→aliases / 冲突→conflicts）| 一致性（§3.9）|

**验证**：现有 PRD/文档 → convert → 规约格式 + validate 通过 + 场景不丢；同指进别名表（检索展开）+ 冲突进裁决队列（LLM 只审冲突对）。

### P5 消费接入 + 六维补齐（~4-5 天）

| 任务 | 交付 |
|---|---|
| 结构型 → 硬内核适配器（Hook/CI 消费规约库）| 约束执行（硬约束轨道）|
| 语义型 → 软 Skill 注入 + LLM Warning（软约束轨道）| 教 + 校验 |
| 运维/产品/质量/工程/非功能解析器补齐 | 六维全收 |

**验证**：约束层按类型消费规约库（结构→硬内核 / 语义→软 Skill）；六维样例全部可解析/索引/检索。

### 依赖与总工作量

```
P1（骨架）→ P2（版本同步）→ P3（两级图可视化，依赖 P1/P2 数据）
                 ↘ P4（语义+转换+一致性）→ P5（消费+六维）
总计 ~2.5-3 周（单人 agent 辅助）
```

## 7. 验证方案

- **后端**：规约库扫描建索引 → 检索命中（类型/名称/组件/规则/引用 + FTS5 词法）；跨规约引用解析；lockfile 锁定 + 版本漂移告警（--frozen）；validate 壳校验全绿
- **两级图**：文档层聚合边（N 条目边 → 1 文档边 + 计数）+ 条目层下钻；维度分区渲染；架构图节点下钻
- **语义一致性**：同指进别名表（检索展开不遗漏）；冲突进裁决队列（壳矛盾信号命中数值/强度/枚举）；冷启动导入无 delta（一次性审查建基线）→ 之后 delta 生效
- **前端（控制台）**：两级图画布渲染；点节点影响面；版本化时间线（语义 diff，基于 versions 快照 + deltas）；IDE 一键同步
- **Agent 消费**：外部 CC 在项目里 grep 同步副本；grep 缺失 → 壳索引术语发现 → 二次检索
- **回归**：项目 `.speccode/` 现有消费路径（guard-validate/检索/画布）不破坏

## 参考

- 知识库：Obsidian Vault Architecture（frontmatter 元数据 + 脚本重建索引 + 三层链接）、Confluence（教训：要刻意基线不要自动逐版历史）
- RAG 取舍：SQLite + FTS5/实表替代向量库（确定性检索）、cnoe-io 结构化+非结构化统一
- 规约先例：OpenSpec（git 目录结构、命名 header 主键、delta 四操作、Stores 引用不内联）、spec-kit（稳定 ID 体系 FR/SC、模板脚手架、version-guard）、Samospec（SPEC.md + 副产物 JSON 壳）、C.A.S.A（三层混合）、ADR/MADR（frontmatter 壳）、EARS（SHALL 句式 → Gherkin）
- 转换工具：Specular（PRD→YAML）、bmad-spec（任意输入→SPEC.md + open_questions[]）、prd-creator（分层 LLM + validate）、HighHarness（spec_version 迁移）
- 跨项目共享：OpenSpec Stores/cross-root references、specsync（depends_on）、OAS registry（oa://...@1.0.0）、FHIR packages（npm 式规约包）、pnpm Catalogs
- 版本化：openapi-changes（结构化语义 diff）、deno.lock / Verdaccio（确定性 lockfile）、Anoma specs（规约自身 SemVer + Keep a Changelog）
- **内部依据**：《SpecCode 两类规约处理分析》（壳+核统一范式，OpenSpec/spec-kit/ArchUnit/C.A.S.A/Graphenium 五项目分析）、《SpecCode 约束层设计与开发.md》§1.5 信号模型
