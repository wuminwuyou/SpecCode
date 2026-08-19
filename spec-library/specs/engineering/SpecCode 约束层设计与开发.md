---
type: design
---
# SpecCode 约束层设计与开发（约束型 Harness：规则引擎 + 护栏 + spec coding）

> 本文档是 SpecCode 约束层（规则校验 + Agent 约束）的**设计**文档。
> 回答两件事：
> 1. **认知**——为什么传统代码模型是确定性的、LLM/Agent 是"黑盒"，成熟系统如何应对（确定性留核心、黑盒留边缘）。
> 2. **实现**——约束型 Harness 三组件（引擎/护栏/教）怎么设计。
>
> 关联：技术设计 §3.3（基线）/§4.3（规则引擎）/§4.5（编码护栏）；《SpecCode约束层开发日志.md》（开发记录/实测/版本工作日志）；参考实现 ArchUnit（开源项目参考/ArchUnit-main）。

---

## 0. 定位与术语：引擎（评估）× 护栏（拦截）× spec coding（教）——组合才是约束型 Harness

> 三件事拆开，"引擎"才名副其实：**引擎只算违规，护栏才执行拦截**。

| 组件 | 职责 | 性质 | 来源/方向 |
|---|---|---|---|
| **规则引擎** | **评估/算法分析**：规则 × 规约/代码 → **计算出违规** | ✅ 确定性（零 LLM） | **拆解复现 ArchUnit 设计模式**（selector + condition DSL、谓词库、冻结/基线、豁免、白名单、空守卫），作用在规约模型上 |
| **护栏（Guard）** | **拦截/动作**：把引擎产出的违规变成阻止（hook deny、CI 阻塞、New/Known 基线门禁） | ✅ 确定性 | 技术设计 §4.5 已定（`/guard/*`、双通道） |
| **spec coding（教）** | **教**：上下文注入 + skill/命令文件，让 agent 写前知道约束 | 软约束（上下文级） | 上下文注入（CLAUDE.md@/AGENTS.md/.cursor）+ skill 机制 |
| **约束型 Harness** | 完整约束闭环 | = 引擎 + 护栏 + 教 | SpecCode 产品本体 |

- **规则引擎 = 评估（算法分析）**，不是"拦截"——它计算违规，不执行阻止。方向是学习拆解 ArchUnit 的设计模式（非复刻 Java 字节码语言模型），Rust 复现并适配到规约模型（§6 引擎 v2）。
- **护栏 = 拦截（动作层）**——hook deny / CI 阻塞 / 基线门禁。技术设计 §4.5 的"双通道护栏"。
- **教 = spec coding**——把规则变成 agent 能读/能用的东西（上下文注入 + skill），软约束。
- **顺序**：先做教（低成本补全产品闭环），再做引擎 v2（ArchUnit 设计模式），护栏动作层随引擎逐步接入。
- **里程碑重排**：M2 规约级（已完成）→ **M2.5 代码级增量检查**（/guard/validate，提前到 M3 前）→ M3 语义规则 + 豁免裁决 → M4 CLI/CI。

---

## 1. 概念框架：确定性核心 × LLM 黑盒

### 1.1 传统代码模型为什么是确定性的

你学过的代码模型（编译器、类型检查器、单元测试、静态分析）全部是**确定性函数**：`输入 → [纯函数/规则] → 输出`（同一输入永远同一输出）。编译器、类型检查器、ArchUnit 都是"事实判定器"——对代码里已存在的静态事实做匹配，规则可穷举、结果可复现、行为可证明。

### 1.2 LLM/Agent 为什么是"黑盒"

LLM 不是函数，是**采样器**：概率性（同样 prompt 不同结果）、上下文依赖、非可证明、幻觉风险。**"让 LLM 判断架构是否合规"不可靠——你无法用概率采样做门禁。**

### 1.3 成熟系统的应对：确定性留核心，黑盒留边缘

```
LLM/Agent（黑盒）→ 产生代码/想法 ─▶ 确定性防火墙（hook/规则引擎/CI）─▶ 放行或拒绝（带理由）
```

**核心原则：prompt 里的规则是建议，hook/CI 里的规则才是约束。**
- LLM 负责"创造"（写代码、判断语义意图、补语义描述）
- 确定性层负责"裁决"（新代码是否违反架构规则 → 是/否 + 理由）
- 防火墙隔离：LLM 自由生成，但生成物必须过确定性检查

### 1.4 SpecCode 的分层哲学

| 层 | 角色 | 确定性 | 实例 |
|---|---|---|---|
| **规则引擎**（M2） | 裁决：architecture.yaml 的 DENY 规则 → 违规 | ✅ 确定性（零 LLM） | `RuleEngine::validate`，9=9 实测 |
| **基线**（M2） | 裁决：New/Known 增量 | ✅ 确定性 | `ruleId+指纹+from+to` 唯一键 |
| **SEMANTIC 规则**（M3） | 判断：纯语义意图 | ⚠️ LLM/人工 | 语义 → 确定性谓词优先，LLM 兜底 |
| **Agent 约束**（本文） | 拦截：写前注入/写中 hook/写后 CI | ✅ hook/CI 确定性 | 四步闭环 |
| **LLM 恢复架构**（M1） | 创造：从证据合成实际架构 | ⚠️ LLM（受证据约束防幻觉） | spec-algo-llm |

关键：**LLM 只做"从不确定到确定"的翻译/判断，一旦产出结构（architecture.yaml 规则、代码），就进入确定性管线**。SpecCode 的差异化就是这条确定性的裁决链——OpenSpec/spec-kit 没有它，只能靠 LLM 自评。

---

## 1.5 信号模型：统一处理结构重型与语义重型信号

**目标**：一条统一机制处理从**强结构型（Strongly Structural）**（架构规约：主要结构 + 部分语义）到**强语义型**（产品/业务文档：主要语义 + 部分结构，可知识库化）的全部信号。设计依据：OpenSpec / spec-kit 语义处理研究（§4.2）——**注意：统一管线是设计综合，非成熟方案，§1.5.4 有诚实定性**。

### 1.5.1 信号定义：结构化壳 × 语义核

一个信号（Signal）= **结构化壳 + 语义核**，结构化程度是一条轴：

```
结构化程度（structure）
  高 ─────────────────────────────────────────────────────── 低
架构规则(scope/type/from/to)   语义需求(ID+MUST+场景+SC)   知识块(文档chunk)
确定性硬拦 ←──────────────────── LLM判定Warning ────────→ 纯教(注入)
```

```
Signal {
  id: 稳定标识（架构 ruleId / 语义 Requirement 名·FR-###）   ← 身份，可寻址节点
  kind: structural | semantic | hybrid
  结构化壳: scope/type/from/to（架构）；MUST强度+优先级+ID（语义）
  语义核: description/text（架构语义部分）；需求正文/场景/成功标准（语义文档）
  强度: RFC 2119 梯度（MUST 硬 / SHOULD 软 / MAY 信息）
  归属: 所属模块/组件（文件路径即归属，OpenSpec 模式）
  演化: delta 四操作 + 归档（事件日志）
  rationale: 决策依据（防再生成丢失，spec-kit 教训）
}
```

### 1.5.2 统一处理管线（四步，两端共享，占比不同）

1. **结构化（structure）**：提取可确定性校验的壳
   - 架构端：from/to/scope/type → 确定性
   - 语义端：ID + MUST 关键词 + GIVEN/WHEN/THEN 场景 + 优先级 → 半结构化（OpenSpec 范式：Requirement 名 = 身份，场景 = 可测试证据，SHALL/MUST = 强度编码）
   - **确定性 linter 管"身份/归属/演化/合法"；LLM 管"真值/对齐"**——两轨独立互不替代
2. **关联（associate）**：信号 ↔ 架构实体
   - 架构端：规则 from/to 直接引用模块/组件
   - 语义端：**文件路径即归属**（语义 spec 落在哪个模块的容器 = 关联成立，不建引用图）；**两跳派生链** spec→data-model/contracts→tasks→代码（spec-kit：概念→数据模型、story→端点、验收场景→测试）
3. **时序（evolve）**：delta 四操作 + 归档（知识库事件日志）
   - ADDED/MODIFIED/REMOVED/RENAMED；**MODIFIED 整块替换 + 场景丢失检测**（防语义演化静默丢细节，OpenSpec 不变量）；RENAMED 保身份（改名≠删+加）
   - **归档保留 Reason**（变更意图，不只存变更事实）；Living spec（spec 契约，下游可再生成）+ rationale 字段
4. **执行（enforce）**：结构化 → 硬拦（确定性引擎）/ 语义 → LLM 判定 Warning / 纯信息 → 教（注入）
   - 结构：确定性引擎（M2 已做）
   - 语义：LLM 判断（锚定确定性 ID，**非破坏性修订** append-only）
   - 纯信息：注入 agent 上下文

### 1.5.3 检索：统一按需（两端同一机制）

- `file → module → 相关信号`（结构规则 + 关联语义需求 + 知识块）
- 架构端：结构化过滤（YAML 原切片，§3.2.3）
- 语义端：**三通道确定性检索（2026-08-19 定稿，不引入 RAG/embedding）**——壳精确（SQLite B-tree）+ 词法（FTS5/BM25）+ Agent grep/ripgrep；语义规约穿"壳"（ID/强度/场景）确定性寻址，核（正文）由 LLM 判断。**RAG 向量召回不用**（不可靠 → agent 误以为已获足够知识；包体积 100MB-1GB 违背轻量定位）——详见《SpecCode 规约库设计.md》§3.8。

### 1.5.4 开源依据（诚实定性，2026-08-16 修正）

> ⚠️ **本文档的统一信号模型（§1.5）是设计综合，不是已验证的成熟方案。** 需明确区分"有成熟实现可借鉴的部分"与"待验证的创新部分"：

**两个开源项目（OpenSpec / spec-kit）实际验证了什么**：
- ✅ **已验证**：语义重型端的 **① 结构化**（Requirement 名=身份 + MUST 强度词 + GIVEN/WHEN/THEN 场景 + 稳定 ID）和 **③ 时序**（delta 四操作 + 归档保留 Reason + 场景丢失检测 + Living spec）——这两个组件有完整成熟实现。
- ⚠️ **部分验证**：语义端的 **④ 消费** 只有"LLM 事后 verify/converge"（post-hoc、软、可跳过），**非** harness 按需检索+注入+拦；**② 关联** 只有"文件路径即容器"+"派生工作流"，**非**运行时信号↔代码实体关联图。
- ❌ **未覆盖**：两个项目都**只有语义重型端**，没有结构重型（架构约束）模型，更没有"两端统一 + 四步完整 + 运行时按需消费"的完整管线。

**因此**：
- 骨架原理（"语义穿上一层确定性可解析的壳，内核保持自由"、"确定性层管身份/归属/演化/合法、LLM 层管真值"）**被验证**——可信。
- 统一管线（两端四步 + 运行时按需消费 + 结构端运行时化）**是设计假设**——是 SpecCode 的创新/差异化空间，不是成熟方案（待 §7 后续里程碑实现验证）。

**结构重型端调研（2026-08-16 web）**：没有项目完成结构重型完整四步。
- ✅ **① 结构化 + ④ 消费**有成熟项目：C.A.S.A（[npm](https://www.npmjs.com/package/@aillomai/casa)，`.casa` Core 架构边界/依赖方向/API 契约 + 多 agent 适配器 + 质量门禁，最接近完整 harness）、RuleKitX（三层内存 + XML 规则注入）、Agentic Architect（层边界 .mdc）、ai-native（MUST/NEVER 宪法）。
- ⚠️ **② 关联**（运行时信号↔代码实体）仅部分：C.A.S.A 的 context maps / drift detection。
- ❌ **③ 时序**（基线/冻结/演化）几乎所有项目缺失——没有谁把 ArchUnit freeze/baseline/rebase 做进 agent harness。
- 学术佐证（[arXiv 2604.04990](https://arxiv.org/html/2604.04990v1#2)）：现有 guardrails 都是**反应式**约束，**主动式治理工具尚不存在**。
- **SpecCode 差异化点**：把 **③ 时序**（ruleId+指纹+from+to 基线、rebase、豁免、delta 演化）做成运行时信号处理——这是结构重型四步里没人做的一块。

---

## 2. M2 规则校验核心（确定性地基）

**目标**：把 architecture.yaml 的规则层变成可执行约束。交付物 = **规则引擎（分层校验）+ 基线 + 增量拦截**，是 M3/M4 的校验地基。

> 里程碑编号说明：PRD §3.0 功能总览表沿用 V2.3 旧编号（画布=M2、规则=M3），**以 §6.1 与技术设计 §5 为准**（M2=规则校验核心、M3=确认与编辑）。

### 2.1 规则引擎（spec-domain::rule_engine）

`RuleEngine::validate(modules, components, relations, rules, exemptions) -> ValidateResult`
（`ValidateResult { violations, warnings }`，warnings 承载空规则守卫等配置告警）

- **DENY 规则 → 违规**（确定性，零 LLM）：
  - GLOBAL DENY（module 对 ma→mb）→ 聚合其下所有跨模块组件边，**每个组件边计一条违规**（组件粒度，from/to = component id，与前端 layout 节点 id 对齐）——Unibridge 实测 9=9
  - LOCAL DENY（component 对）→ 直接匹配组件边
- **豁免判定前过滤**：构建豁免键集合 `(from,to)`，在 DENY 匹配前把被豁免的边整体忽略（ArchUnit ignoreDependency 语义）
- **ALLOW 规则**：M2 不生效（反向生成的 LOCAL ALLOW 是「豁免候选」，M3 架构师裁决后转真正的 exemptions）
- **SEMANTIC 规则**：M2 跳过（M3 LLM/人工判定）
- **空规则守卫**（ArchUnit failOnEmptyShould）：规则引用未知对象 → 记入 warnings，scope 拼错的空转规则不静默通过

### 2.2 基线（spec-domain::baseline）

- 文件：`<项目>/.speccode/.architecture/baselines/baseline-<projectId>.json`
- **唯一键 = `ruleId | fingerprint(规则定义) | from | to`**——规则语义变更 → 指纹变 → 键失效 → 触发「再基线」决策（对照 ArchUnit 用规则描述当 store key 的教训，防静默放过新语义下的存量违规）
- diff：当前违规键 ∈ 基线 known → **Known**（存量技术债，不阻断）；∉ → **New**（拦截）
- **store 自动缩水**：基线中当前已消失的键 = resolved（已修复）→ rebase 自动移除；重新出现 → 报新增（回归拦截）
- **显式再基线**：`/api/rebase` = 覆盖基线为当前状态（对应 ArchUnit refreeze）；不隐式自动再基线
- **CI 只读**：`/api/check` 禁止写基线（M4 CI 出口加固，对应 ArchUnit `allowStoreCreation=false`）

### 2.3 豁免（exemptions）

- 数据模型：`ir::Exemption { id, from, to, reason }`（依赖级，origin∧target）
- architecture.yaml 可选 `exemptions:` 段（M3 架构师裁决写入）
- 规则引擎判定前过滤（§2.1）
- **裁决闭环（LOCAL ALLOW「豁免候选」→ 真正 exemptions）留 M3**

### 2.4 服务层契约

- `POST /api/check` → `{ success, data: { architecture_type, total, new_count, known_count, resolved_count, warnings, new_violations[], known_violations[], baseline_commit, has_baseline } }`（violation: `{ rule_id, from, to, level: New|Known, message }`）
- `POST /api/baseline` → `{ project_id, commit, known_count, path }`（commit = git HEAD，非 git = "no-git"）
- `POST /api/rebase` → 同上（覆盖基线）
- 项目路径：`test/UnibridgeBackend/.speccode/.architecture/`（MVP 固定；共享路径函数在 `api/mod.rs`）

### 2.5 前端消费

- 画布加载时并行 `fetchLayout()` + `fetchCheck()`，违规由服务端规则驱动
- **移除前端几何违规检测**（Y 层序启发式），改由服务端 DENY 规则判定
- New 违规边/节点染红（#ef4444 + ⚠ + 动画）；Known 染琥珀（#f59e0b，存量技术债）
- 工具栏：`· N new · M known` + 「Create Baseline / Rebase」按钮；无基线提示先建基线

### 2.6 M2.5 代码级增量检查（/guard/validate）——Graphenium 深挖产出（2026-08-17）

**目标**：检查 agent 新写的代码（变更文件）是否违反规则——这是写中拦截（§3.3）和语义检查（M3）的代码级事实来源。**设计依据：Graphenium 核心设计深挖（《两类规约处理分析.md》第五部分）**。

**核心设计（直接可落地）**：

1. **import 级精确解析（不完整升级 tree-sitter + 跨文件解析）**：
   - Java：tree-sitter 只匹配 `import_declaration` → 取 `scoped_identifier`/`identifier` 全文（全限定类名）→ `trim_end_matches(".*")` → `make_id` 归一化（`com.example.Foo` → `com_example_foo`，幂等）
   - `emit_import` 的**占位节点 + last-write-wins 绑定**：import 目标先插占位（单文件不悬空），真实节点覆盖占位 → import 边自然绑定
2. **diff 范围控制（比 Graphenium 整文件重扫更轻）**：只对 **git diff 新增/修改的 import 行**提取依赖；未变更行跳过
3. **模块归属 = 最长包前缀匹配**：全限定类名 → 最长包前缀匹配到模块白名单表 → `globset` 判定（`from_pattern` 匹配变更文件路径，`to_pattern` 匹配目标模块路径，纯边级判定不依赖图）
4. **五关系聚合（防漏绕层）**：`calls/imports/inherits/implements/contains` 统一投影成 `depends_on`——分层校验基于合并后的依赖，否则只查 imports 漏掉继承/调用绕层
5. **反绕过 = BFS 传递闭包（不引入 Datalog）**：`bypasses_layer(X,Y,Z) :- depends_transitive(X,Z), not depends_transitive(X,Y)` 语义——"X 传递依赖 Z 但不经过允许的中间层 Y"；只对**变更文件的 diff 新依赖**做闭包查询（控制爆炸，Graphenium 全图 O(n×m)）
6. **增量 = 双向 import 索引**：`file→imports` + `imported_by` 反向表持久化，避免全库重扫；变更文件旧依赖边**整组删再插**（防陈旧残留误报）

**明确不搬**：Salsa 增量引擎（单文件校验过度设计）、ΔQ 模块度门禁（Louvain 软性信号，非确定性违规判定；若未来做 /guard/plan 变更规划预览再考虑）。

**接口契约（草案）**：`POST /guard/validate` 输入 `{ file_path, diff, baseline_commit? }` → 输出 `{ new_violations[], warnings[], module_of_file }`——命中 New 违规供 PreToolUse 预检 deny / PostToolUse 兜底（§3.3）。

---

## 3. Agent 约束层机制（约束型 Harness）

### 3.1 整体流程（四步闭环）

```mermaid
sequenceDiagram
    participant User
    participant Agent
    participant SkillEngine as 技能引擎(软信号/教)
    participant Kernel as 硬内核(确定性算法)
    participant Hook as Pre/Post Tool Hook
    participant Repo as 代码仓库/文件系统

    User->>Agent: ① 提示词("加个支付接口")
    Note over Agent,SkillEngine: 步骤1 技能触发与软注入
    Agent->>SkillEngine: 解析意图，匹配路由表(正则，零LLM)
    SkillEngine-->>Agent: 命中→只加载该Skill索引/全量 + 产品设计信号
    Note over Agent,Kernel: 步骤2 路径决策与硬拦截
    Agent->>Hook: 调用 edit/write (路径: /controller/Pay.java)
    Hook->>Kernel: 拦截，传目标路径
    Kernel-->>Hook: 返回局部规约(YAML切片：禁止依赖DAO)
    Hook-->>Agent: 注入硬约束信号 + 预检deny(若违规)
    Agent->>Repo: 修正路径并写入(/service/PayService.java)
    Note over Agent,Kernel: 步骤3 写中增量检查(护栏)
    Agent->>Kernel: (PostToolUse) 提交写入内容
    Kernel-->>Agent: 检测违规(引用了OrderDAO) → block反馈 + reason
    Agent->>Agent: 自动修正/移除违规引用(护栏自愈)
    Note over Agent,Kernel: 步骤4 写后全量检查(CI/门禁)
    Agent->>Kernel: Git Commit/PR 触发全量扫描
    Kernel-->>Agent: 发现违规 → 交互期: 软升级(理由/warning) | 提交期: 硬阻塞
    Agent->>Repo: 应用修复 / 退回步骤2 / 架构师裁决豁免
```

**四步语义**：
- **步骤1 = 教**（skill 路由注入，软）——路由表匹配意图，只加载命中的 skill，不加载全量
- **步骤2 = 教 + 拦**（一个 PreToolUse hook 两件事：按文件路径检索注入 YAML 切片 + 预检 deny）
- **步骤3 = 拦（软）**（PostToolUse 写后即时补检，block 反馈 + 模型自纠，见 §3.5 软升级）
- **步骤4 = 拦（硬）**（写后全量：交互期软升级 / 提交期硬门禁 + 架构师豁免出口）

### 3.2 教：常驻薄索引 + 路由表 + 按需检索

**目标**：agent 写代码前"知道"约束，且项目再大也不爆 token。**设计原则：常驻上下文只放薄索引，全量内容（skill 指令 / 规约）按需加载。**

#### 3.2.1 常驻薄索引（贯穿全程）

常驻上下文（CLAUDE.md `@` 引入，压缩后仍保留）= 三个薄文件：
1. **模块边界表**：模块 id/name/level/kind（几行 YAML）——agent 始终知道"有哪些模块、各在哪层"
2. **路由表**（routes.yaml）：意图正则 → skill 映射（见 3.2.2）
3. **Skill 索引**：{ skill 名, 一句话描述, when_to_use, 命中 routes }（不装全量指令体）

> 语言：给模型的部分（模块表/路由/索引）用**英文 + 结构化**（token 省、指令遵循可靠）；CLAUDE.md 给人看的说明可用中文。

#### 3.2.2 路由表与双层触发

路由表（YAML，常驻）把意图正则 → 技能包：

```yaml
skills:
  specguard:
    description: 加载架构约束、自检、回答依赖是否允许
    routes:
      - pattern: "(架构|约束|依赖.*允许|allowed|constraint|before writing)"
  gen-rules:
    description: 重新生成规则上下文
    routes:
      - pattern: "(重新生成.*规则|regenerate.*rules)"
```

**双层触发**（避免"agent 可能不走路由"的软约束问题）：
- **教**：路由表常驻，agent 可自路由（灵活）
- **拦**：**UserPromptSubmit hook** 正则匹配 prompt → 命中 → 注入该 skill 全量文本（确定性，agent 忘路由也触发）

**正则 vs Embedding**：要"零 LLM 调用"就用**纯正则**（确定性、可测试、零成本）；Embedding 本质是模型调用，仅作正则未命中时的可选兜底——若需 Embedding，优先用开源项目（无训练条件），否则记录待开发。

**Skill 格式与触发（决定）**：
- **目标格式：仅 Claude Code + Codex 双格式**（参考 gstack 等常见 skill 项目设计 + 两个成熟 AI 代码 IDE 的处理方式，利用 skill 插件特性；后续学习其设计方法自研 IDE，不照搬）。
- **触发用成熟机制，不自己探索**：CC 原生 skill 触发（`/name` 或 description/triggers 匹配）+ Codex 的 hooks/AGENTS.md 机制。优先实现现在能做的（薄索引 + 检索 + hook 骨架）。

> 产品/业务信号（SEMANTIC，如"支付需遵循 TCC"）**后置到 M3+**——本流程图是 spec coding 模式的通用描述，步骤 1 的"产品设计信号"非当前实现范围。

#### 3.2.3 按需检索：返回 YAML 原切片（不翻译）

> **核心：architecture.yaml 是单一真相源，agent 和架构师（人）共同消费同一格式。检索返回 YAML 原切片，不翻译成 markdown。**

- **内核检索 API**：输入 `file_path`（或模块 id）→ 输出该文件所属模块 + 相关规则 + 相关豁免的 **YAML 切片**
- **检索算法**（纯过滤，数据全在 architecture.yaml，无需第二个数据源）：
  ```
  file_path → 类全名(Java: strip src/main/java/+.java) / 目录路径(非 Java)
    → 匹配 component.packages → component_id
    → component.module_id → 所属模块
    → 相关规则 = rules 里 from/to ∈ {该模块(GLOBAL) / 该组件(LOCAL)}
    → 相关豁免 = exemptions 里涉及该组件
    → 输出 YAML 切片：该模块 modules 段 + 相关 rules + 相关 exemptions
  ```
- **触发**：PreToolUse hook 读 `tool_input.file_path` → 检索 → 注入（harness 确定性触发，不靠 agent 判断）
- **粒度**：只返回相关模块的切片（模块边界 + 该模块的规则），不输出完整规约 → 大项目不爆 token
- agent 主动查询（`/guard/validate` "这个依赖允许吗"）只作**次要通道**

> **YAML + 双重消费（agent/人共同消费同一格式）是正确设计**：agent 拿切片、人看全文，同一格式同一文件零漂移；按需检索解决全量注入爆 token + 路径注入不保证遵守两个问题。早期"注入整个 yaml / 注入路径"是未考虑按需检索的朴素方案，被本机制取代。
>
> ⚠️ **修正记录**：早期实现 `gen-rules-agent` 把 architecture.yaml 翻译成 markdown 表格（rules-agent.md），违反"YAML 单一真相源 + 共同消费"设计——**已废弃该方向**，改为 YAML 原切片检索。

**注入通道（按 agent 选）**：CLAUDE.md `@薄索引文件`（常驻）/ Codex 内联 AGENTS.md / Cursor `.cursor/rules` globs（文件粒度省 token）；**SessionStart hook** 每次启动/恢复/压缩后重水合，防压缩丢失。

#### 3.2.4 语义端教 Agent 的机制（强语义型信号，2026-08-17 定稿）

**定位**：语义信号**无法内容硬约束**（概率性判不了对错），但**"检索过程"可以确定性门禁**——语义端的教 = **软内容 + 硬过程**。

1. **检索工具（网络搜索式）**：语义端提供检索内核，形似内部搜索引擎——**关键词锚点（ID/标题/描述）+ 向量召回（embedding）双通道**。检索结果同时给出关键设计文档 + 上下关联文档，快速定位设计目标与处理办法。
2. **初始注入**：会话开始注入指令，要求 agent **在规划代码开发前主动检索**（对应 OpenSpec/spec-kit 的"先研究后实现"模式）。
3. **Pre-Edit 过程门禁（确定性）**：agent 请求 Edit/Write 时，hook 检查**本次任务工具调用历史**——该文件所属模块的信号是否已检索。触发范围收敛到：**首次触碰某模块** / **改动引入新跨模块依赖**。未检索 → 拦截询问"信息是否明确？是否先检索？"；满足条件（已检索或明确声明信息足够）→ 放行。
4. **语义信号来源**：**用户上传**（ADR/需求文档，markdown），上传后算法处理成 LLM 消费数据。检索索引 = **ID 锚点 + 向量**（精确查找走 ID/标题，语义召回走向量——向量对语义端是主通道，ID 是精确锚点）。
5. **分岗位维护**：架构规约=架构师、PRD=产品经理、ADR=架构师——职责分离。
6. **验证**：PRD 记录实际团队测试过"教"的有效性；"教"的信息在 agent 处理中的占比不可精确测（黑盒），但实际团队验证有效，可信。

### 3.3 拦·写中：PreToolUse hook（检索注入 + 预检 deny 一个 hook）

**目标**：agent 每次写/改文件时，按文件检索注入相关约束（教），并对本次改动做增量校验、违规预检 deny（拦）。**一个 hook 两件事**。

**机制**：PreToolUse hook（matcher `Edit|Write`），脚本从 stdin 读工具 JSON：
1. **检索注入**：读 `tool_input.file_path` → 内核检索该文件所属模块的 YAML 切片 → `additionalContext` 注入
2. **预检 deny**：把增量片段 + 受影响文件发 `/guard/validate` → 命中 New 违规 → `permissionDecision: deny` + 理由

```json
// 命中违规 → 返回 deny + 理由
{ "hookSpecificOutput": { "hookEventName": "PreToolUse",
   "permissionDecision": "deny",
   "permissionDecisionReason": "新代码违反规则 r-g-002：domain 不能依赖 application" } }
```

**⚠️ 技术实现问题（必须先解决）**：此机制依赖的**后端是代码级增量校验（M2.5 `/guard/validate`），不是 M2 的规约级 `/api/check`**。
- M2 `/api/check` 校验 architecture.yaml 里**已记录的 relations**（上次恢复产物）对规则的符合性，**不扫描代码**。agent 给文件新增 `import com.domain.AuthService` 时，architecture.yaml 没变 → check 恒返回 0 new → **hook 形同虚设**。
- `/guard/validate`（代码级增量，M2.5）：① 变更文件 → 组件 → 模块归属（`component.packages` + 路径→模块解析）；② 解析 diff/new_string 的新依赖（至少 import 级）；③ 新模块边对照 DENY 规则 + 豁免 → New 违规
- **spec-代码漂移**：不能对规约 relations 做 diff 判 New——代码里已存在但未恢复的边会误报。必须用代码级事实。

**关键事实**：
- PreToolUse 在**所有权限模式**下生效（含 `--dangerously-skip-permissions`），hook 是独立进程，**模型无法推理绕过** → 相对 `permissions.deny` 数组（对文件工具不可靠）的关键优势。
- matcher 只按工具名过滤，**文件路径过滤必须在脚本里读 `tool_input.file_path` 自己做**。
- 增量而非全量：只把增量片段 + 受影响文件发 `/guard/validate`，命中 **New** 违规才 deny；**Known**（基线存量）放行。

**⚠️ "硬强制"对 Edit/Write 是过度承诺**：PreToolUse 的 deny 对 Bash 可靠，但 **Edit 的 deny 已知可能被忽略（issue #37210）**——而我们要拦的恰是 Edit/Write。写中真实形态 = "deny（尽力）+ PostToolUse block 反馈（靠模型自纠）"，**真正硬门禁在写后 pre-commit/CI**。缓解：加 **PostToolUse(Edit|Write) hook**（写完后 diff 喂 `/guard/validate`，命中 New 则 block 反馈）；或 deny 同时 `chmod 444` 使文件只读。

**本机现成骨架**：gstack `/freeze` 的 `check-freeze.sh`（stdin JSON 解析 + permissionDecision deny 完整实现）——替换判定逻辑为代码级增量校验调用即可。

### 3.4 拦·写后：pre-commit / CI（硬门禁）

**目标**：提交/PR 时全量校验，New 违规阻塞。

**机制**：
- git pre-commit hook → `/guard/compliance`（**只读，禁止写基线**）→ 结构违规 New 退出非零阻塞提交
- CI/PR gate → 同检查（对应 ArchUnit `allowStoreCreation=false`：CI 不能偷偷改基线）
- 已修复违规连基线更新一起提交 → store 的 git diff 即消债进度
- **唯一豁免出口 = 架构师裁决 → exemptions**（M3），不是 agent 自豁免

**与 M2 完全对齐**：`ruleId+指纹+from+to` 唯一键 + store 自动缩水 + 显式 rebase = ArchUnit freeze 语义，且规避其行号/文本匹配两个坑。

### 3.5 信号分层与违规分级（出口条件）

**两类规约区分**——`type` 决定执行方式，`level` 决定信号强度，**两者正交**：

| | 架构结构约束 | 业务/产品信号 |
|---|---|---|
| type | **ALLOW / DENY** | **SEMANTIC** |
| 判定 | 确定性（可穷举） | 概率性（LLM/人，M3） |
| 执行 | 硬引擎（规则引擎） | 软（注入 + LLM 检查） |
| 违规级别 | **Critical**（硬拦） | **Warning**（软提醒，带 reason） |

> SEMANTIC 能结构化降维的（"支付类必须带 @Transactional"→ 注解谓词）**优先转 DENY**，真剩的才留 SEMANTIC（ArchUnit 教训）。

**违规出口（升级策略）**：

```
交互期（步骤2/3，软升级——不打断 agent 流程，收集理由供审查）：
  违规 → Agent 给理由 → warning 标记放行（reason 留存）
       → 连续第2次 → 强制输出原因（提示词注入）→ 检测到原因 → warning 放行
       → 第3次 → 无条件放行 + 危险标记（建议审查）
提交期（步骤4/CI，硬门禁——agent 不在，diff 要合入代码库）：
  结构违规 New → 阻塞合并；唯一出口 = 架构师裁决 → exemptions（M3）
  （语义 Warning 不在此列，本来就是软信号）
```

**关键分界**：交互期软升级 ≠ 提交期硬门禁。结构违规的"agent 理由"**不能自豁免**（那是 agent 给自己开绿灯），要导向架构师裁决。

### 3.6 违规展示

- 信号：**Critical 红 / Warning 琥珀 / Info 灰**
- **diff 视图**：违规标注在改动上，LLM 产出的 reason 并排显示 → 架构师审查一眼看到"哪条边违规、为什么"
- 带理由放行的违规在 diff 留痕，可追溯（供步骤 4 审查 / 后续豁免裁决）

---

## 4. 开源学习综述（设计依据，2026-08-16 研究）

### 4.1 ArchUnit（Apache 2.0，本地副本）——冻结/规则模型/豁免的权威参考

**最重要认知：冻结 ≠ 豁免，两个正交机制。**

| | 冻结（FreezingArchRule） | 豁免（ignoreDependency / @ArchIgnore / ignore_patterns） |
|---|---|---|
| 时机 | 违规产生**后** | 违规产生**前** |
| 行为 | 仍检测、仍计数、显示在「已知违规」列表，**只是不失败** | 判定前过滤，**根本不算违规**，不进任何报告 |
| SpecCode 对应 | **基线**（New/Known diff） | **exemptions**（依赖级豁免） |

- **冻结机制**（FreezingArchRule，装饰器）：首次运行写 store（=建基线）→ 有基线后逐条匹配（命中=已知过滤，未命中=新增失败）；**store 自动缩水**（已修复违规自动移除、回归重新拦截）；**refreeze** 开关 = 显式接受当前违规为新基线；**CI 开关** `allowStoreCreation=false`/`allowStoreUpdate`。
- **存储/匹配**：store 是纯文本行（含 `(File.java:line)` 源码位置），入 VCS 用 diff 当消债进度；匹配 = 文本归一化（忽略行号/$N，**保留文件名**）——同文件行号挪动仍已知、换文件算新增。
- **规则模型**：规则 = **选择（ClassesTransformer）+ 判定（ArchCondition）+ 描述 + 自由文本** 四层正交。`init/check/finish` 三段式（init 缓存全量、finish 跨对象聚合）。违规粒度 = **每个依赖边一条**。
- **白名单 vs 黑名单**（Architectures）：分层架构刻意只做白名单（`mayOnlyBeAccessedByLayers`），理由：**黑名单会漏「绕过」**——`Persistence → somehelper → Business Logic`，somehelper 不在任何层时黑名单查不出。见 §5 专题。
- **空规则守卫**（`failOnEmptyShould`）：规则筛出 0 个对象时默认报错——scope 拼错的空转规则必须显式暴露。
- **豁免**：`ignoreDependency(origin, target)` = 依赖级谓词（支持 PackageMatcher 通配），判定前过滤；`@ArchIgnore` = 整条规则跳过；`archunit_ignore_patterns.txt` = 消息级全局正则。
- **语义规则处理**：**全部降维成确定性谓词，无 LLM**——命名约定（`haveNameMatching`）、注解规则（`beAnnotatedWith`/`beMetaAnnotatedWith`，注解还是规则数据如 `@AppModule(allowedDependencies=[...])`）、自定义 ArchCondition、架构级（layered/onion/slices/modules/PlantUML 图即规则）。能力边界 = 静态字节码模型（运行时行为、方法体语义做不了）。

### 4.2 OpenSpec / spec-kit——skill/命令文件 + 上下文注入（教而不拦）

| | 机制 | 是否硬拦截 |
|---|---|---|
| **OpenSpec** | 三层结构（`specs/` 真相源 + `changes/` 提案 delta + `archive/` 归档）；`/opsx:*` 斜杠命令（技能文件）+ `config.yaml rules:` → `<rules>` 标签注入 agent 指令 + CLI（validate 文档结构 lint） | ❌ 无确定性代码级约束；语义核验靠 `/opsx:verify`（LLM） |
| **spec-kit** | `specify init` **按 agent 生成技能文件**（Claude Code → `.claude/commands/`、Codex → `.agents/skills/`、Copilot → `.github/skills/`）+ CLAUDE.md `<!-- SPECKIT -->` 标记段 + 宪法注入 | ❌ 过程治理 + 提示注入；`/speckit.converge` 靠 LLM 判断 missing/partial/contradicts |

- **Delta 操作符**（ADDED/MODIFIED/REMOVED/RENAMED）可作 rules 层变更语义。
- **变更范围校验**（`openspec validate <change>`）：只校验该变更的 delta，不重扫全部——增量验证按变更范围正确性的佐证。
- **对 SpecCode 的启示**：确定性规则引擎是差异化空间；"真相源 + 变更提案 + 归档"形态是后续演进方向；rule 语义应可测试（Given/When/Then 违规场景）而非模糊散文。

### 4.3 SonarQube（2025 架构管理）/ jQAssistant（web 调研）

- **SonarQube 架构管理**：current（自动推导）vs intended（架构师定义）架构，每次分析比对出偏差 issues，流入 quality gate；**new code definition**（previous_version/参考分支）做增量——对应我们「结构层 vs 规则层 + git 基线边界」。
- **jQAssistant**：Neo4j 图数据库 + Cypher，concepts（enrich）/constraints（返回行即违规）。规则表达最强但重（需图库），SpecCode MVP 不采用。

### 4.4 eess / VGuard / archguardian / gstack——写中 hook 拦截（拦的实现样板）

- **eess**："prompt 里的规则是建议，代码里的规则逃不掉"——`explain --format agent` 输出命令式哨兵规则块追加进 AGENTS.md/CLAUDE.md（教）；违反时 `check --format json` 把违规+理由+修复喂回编辑循环（拦）。
- **VGuard**：Claude Code PreToolUse hook 检查每次工具调用前的变更，对照规则阻止 + 解释 + 修复建议（拦·写中）。
- **archguardian**：给 Claude Code 装 `.claude/skills/`、给 Cursor 装 `.cursor/rules/` 双通道注入同一套规则（教）。
- **gstack `/freeze`**：本机 PreToolUse hook 骨架（stdin JSON 解析 + permissionDecision deny 完整实现）——"按文件路径做写前 gate"的最简范式，SpecCode 写中 hook 可直接复用。

---

## 5. 白名单机制专题（ArchUnit 论证，采纳与否待深入研究）

### 机制是什么

ArchUnit 的 `LayeredArchitecture` 分层约束刻意只做白名单：
- `mayNotBeAccessedByAnyLayer()`（黑名单：禁止任何层依赖它）
- `mayOnlyBeAccessedByLayers("UI")`（白名单：仅允许指定层依赖它）
- `mayNotAccessAnyLayer()` / `mayOnlyAccessLayers(...)`

白名单表达「X 层只能依赖 Y 层」（`allowOnlyAccessTo`），黑名单表达「X 层不能依赖 Y 层」（`deny`）。

### 为什么 ArchUnit 只做白名单

> **黑名单会漏「绕过」**：`Persistence → somehelper → Business Logic`。若 somehelper 不在任何层里，黑名单规则（Persistence 不得依赖 Business Logic）检查的是「直接依赖」，看不到这条经过第三方中介的间接路径；而白名单规则（Business Logic 的依赖者必须属于 Business Logic/UI 层）会把它判为违规。

白名单 = **封闭世界假设**（明确声明「谁能依赖我」，其余一律不许）；黑名单 = 开放世界（只禁明确禁止的，禁不住的绕路会漏）。

### 与我们现状的差异

我们现状（spec-algo / spec-algo-llm 的 assemble）生成的是**黑名单 GLOBAL DENY**（反向分层：`from.level > to.level` 时禁止依赖）。Unibridge 实测 9 违规正是黑名单语义。白名单能额外拦截「跨层跳过」（如 application 直接依赖 infrastructure 绕开 domain）和「绕过第三方中介」，但需要：
1. 规则生成改为白名单表达（`module X 只允许依赖 {允许集合}`）
2. 架构类型为 layered 时才适用白名单语义（modular-domains 平级模块无层序白名单概念）
3. 与黑名单的重复/矛盾检测

### 结论

**M2 不采纳白名单**（记录机制 + 保留黑名单现状，9 违规已验证清晰）。待深入研究：白名单对「跨层跳过/绕过」的实际拦截效果、生成策略、与黑名单的并存语义——作为后续演进项。

---

## 6. 引擎 v2：拆解复现 ArchUnit 设计模式（拦）

**目标**：把 M2 扁平的 `validate()`（scope/type/from/to 循环）重构成 ArchUnit 式规则引擎，作用在规约模型（L2 模块 / L3 组件 / 关系）上。**只复现设计模式层，不复现 Java 字节码语言模型层**。

### 6.1 复现范围（设计模式层）

| ArchUnit 能力 | Rust 复现（规约级） | 状态 |
|---|---|---|
| 规则 DSL = **selector + condition + description** | `RuleEngine::new(spec).selector(Module("domain").components()).condition(Not(DependOn(Module("application")))).description(...)` | 🔄 待设计 |
| 谓词库（依赖/命名/注解/位置） | `DependOn` / `OnlyBeAccessedBy` / `Named` / `Annotated` / `InModule`（规约对象谓词） | 🔄 待设计 |
| 自定义条件 init/check/finish | Rust trait `SpecCondition { init/check/finish }`（跨对象聚合） | 🔄 待设计 |
| 规则组合 and/or | `rule.and(other)` / `or` | 🔄 待设计 |
| 冻结/基线 | 已做（M2：`ruleId+指纹+from+to`，优于 ArchUnit 文本匹配） | ✅ |
| 豁免 | 已做（M2：判定前过滤） | ✅ |
| 白名单语义 | 原生支持（ArchUnit 论证黑名单漏"绕过"） | 📋 待深入研究 |
| 空规则守卫 | 已做（M2 warnings） | ✅ |

### 6.2 适配与改进（相对 ArchUnit）

- **数据模型**：规约对象（恢复出的模块/组件）而非 Java 字节码类——谓词作用在规约的 packages/relations 上。
- **基线键**：`ruleId+指纹+from+to`（规避 ArchUnit 文本匹配的行号假 diff、改名失配）。
- **SEMANTIC 规则 LLM 插槽**：ArchUnit 没有；DSL 预留"语义条件"（先结构化筛选，真剩的走 LLM）。
- **LLM 语义→谓词编译器**：M3 把自然语言语义规则翻译成确定性谓词（ArchUnit 哲学延伸）。

### 6.3 顺序

1. **先：教**（§3.2 常驻薄索引 + 路由 + 按需检索）——低成本补全产品闭环
2. **M2.5：代码级增量检查**（`/guard/validate`）——提前到 M3 前，为写中拦截 + M3 语义检查提供代码级事实
3. **次：拆解 ArchUnit → 引擎 v2 设计文档**（selector+condition DSL、谓词库清单、LLM 语义插槽）
4. **再：引擎 v2 实现**——为 M3 语义规则、M4 CLI/CI 打地基

### 6.4 ArchUnit 语义降维深挖（2026-08-17，引擎 v2 的语义落点）

**四元组骨架**：每条自然语言规则可规范化为 `(对象域, 布尔谓词, 组合子, 自描述串)`——引擎 v2 的规则模型应基于此：
1. **选对象域**：`classes()/noFields()/noCodeUnits()` → 变换器把输入变成 domain 对象（规约对象 = 模块/组件/关系）
2. **筛对象集**：`that(DescribedPredicate)` 谓词过滤
3. **选条件**：`should(ArchCondition)`——谓词即条件（ConditionByPredicate）或自定义 condition
4. **组合**：`and/or/never/not`（JoinCondition 事件级组合、NeverCondition 事件翻转）
5. **自描述**：谓词构造时携带 `String.format` 描述；事件消息 = `对象描述 + "does not..." + 谓词描述 + " in (位置)"`——**语义规则 → 「描述字符串 + 布尔函数 + 位置集合」三件套**

**语义编码三手段**：
- **命名约定谓词**（`haveNameMatching(regex)`）：正则构建期编译一次，测试期全串匹配
- **注解规则（最强）**：注解双角色——**约束对象**（`isAnnotatedWith` 筛选）+ **规则数据**（`getAnnotation()` 读成员值做白名单）。**语义先"沉淀"到源码注解（谁标注谁就是什么），检查时确定性读取**——比 LLM 生成规则更稳，注解值是人工验证过的结构化数据
- **自定义 ArchCondition（init/check/finish 三阶段）**：`init` 跨对象预计算（如测试类同包：两次 groupingBy + O(1) 查表）、`check` 逐对象（如"只能被 @Secured 方法访问"：遍历 access）、`finish` 跨对象聚合（如"总元素数区间"）

**降维失败边界（引擎 v2 要显式声明）**：跨对象/全集语义（→init/finish）、需注解成员值（→getAnnotation）、继承/多态失真（import 不全漏判）、运行时/行为语义（代理绕过/反射——静态看不到）、`@Retention(SOURCE)` 注解（编译期消失，显式拒绝）。**本质：降维必须落到"静态可观察的结构关系"上。**

**自描述贯穿（写进规约生成模板）**：谓词描述要 `String.format` 参数进入描述（`as("only depend on ... %s", name)`），否则失败报告不可读、基线键也会失效。

---

## 7. 当前实现状态（2026-08-19 更新，C-I 全部完成）

| 能力 | 设计 | 当前状态 |
|---|---|---|
| M2 规则引擎 + 基线 + `/api/check` `/api/baseline` `/api/rebase` | §2 | ✅ 已实现（Unibridge 实测通过）|
| 引擎 v2（DSL + 白名单）| §6 | ✅ 已实现（C 批量）|
| 常驻薄索引 + 路由表 + skill 索引（`gen-teach-index`）| §3.2 | ✅ 已实现（D 教）|
| 按需检索（YAML 切片，`/api/guard` retrieval）| §3.2.3 | ✅ 已实现 |
| 写中（检索注入 + 预检 deny，specguard-hook.py）| §3.3 | ✅ 已实现（E hook）|
| 写后（pre-commit/CI 硬门禁）| §3.4 | ✅ 已实现（F pre-commit）|
| 信号分层与出口（severity）| §3.5 | ✅ 已实现（G）|
| 语义 M3（semantic 摄取 + 关键词检索）| §3.6 | ✅ 已实现（H，embedding 待开源）|
| 时序统一（baseline events 审计轨迹）| — | ✅ 已实现（I）|
| 豁免裁决闭环（`speccode guard exempt` + 组件级精确）| §2.3 | ✅ 已实现（v1.11-1.13，Agent 闭环验证通过）|
| `speccode` CLI 子命令收编（init/eval/guard/teach/semantic/arch）| — | ✅ 已实现（v1.10）|
| `.specCode → .speccode` 目录规范化（全小写）| — | ✅ 已实现 |
| 多语言 AST（java/rust/ts tree-sitter 提取器）| — | ✅ 已实现（py/go/cs 待）|
| 约束层全链路验证（d: 部署 + CC 实测）| — | ✅ 已验证（教冷启动 / hook deny / pre-commit 阻塞 / 豁免闭环）|

> **双轨约束补充（2026-08-19）**：约束层两条轨道——**硬约束**（结构型规约：架构/运维 → 规则引擎 + Hook/CI 确定性拦截，已实现）与**软约束**（语义型规约：产品/质量/工程/非功能 → 软 Skill 写前注入 + LLM Warning 校验，阶段二待补，衔接规约库六维消费路由）。语义→结构降维（ArchUnit 四元组）优先转硬约束。

---

## 8. 遗留与阶段二接口预留

**已完成的接口**（原 M3/M4 项，现已实现）：代码级增量检查（`/guard/validate`，M2.5 ✅）、豁免裁决闭环（v1.11-1.13 ✅）、规约检索内核（`/api/guard` retrieval ✅）、白名单机制（采纳后置）。

**阶段二遗留（2026-08-19 更新）**：
- **软约束轨道**：语义型规约（产品/质量/工程/非功能）→ 软 Skill 写前注入 + LLM Warning 校验——衔接规约库六维消费路由（见 §7 双轨约束 + 《SpecCode 规约库设计.md》）
- **语义检索**：~~知识库化 chunk/embedding~~ → **已改为三通道确定性（grep/FTS5，不引入 RAG）**（2026-08-19 定稿，§1.5.3）
- **规约库消费**：结构型 → 硬内核（Hook/CI）；语义型 → 软 Skill + LLM——规约库六维存储按阵营分流
- **SEMANTIC 规则**：LLM 判定（先"可否结构化"筛选，语义→结构降维优先）
- **M4**：git changed-file 映射 + 代码级重扫描增量（`git::changed_files` 已预留）；CLI/CI 出口加固
- **Skill 层**：仅 CC + Codex 双格式；触发用成熟机制
- 后续演进：规约库（阶段二，设计定稿待开发）；自研 AI 代码 IDE（学习 CC/Codex 设计方法，不照搬）

---

## 9. 参考来源

- Claude Code hooks：https://code.claude.com/docs/en/hooks ；CLAUDE.md/@import：https://code.claude.com/docs/en/memory
- Codex hooks / AGENTS.md：https://learn.chatgpt.com/docs/hooks
- Cursor rules（glob 条件加载）：https://cursor.com/docs/rules
- ArchUnit（本地副本）：开源项目参考/ArchUnit-main（FreezingArchRule、ArchConditions、Architectures、ignoreDependency）
- OpenSpec（本地副本）、spec-kit（本地副本，GitHub 官方）
- **C.A.S.A（本地副本 2026-08-16 克隆）：开源项目参考/casa**（Node/TS，完整 agent harness：`.casa` specs/governance/quality-gates/adapters 多 agent 适配——看完整 harness 形态）
- **Graphenium（本地副本 2026-08-16 克隆）：开源项目参考/Graphenium**（Rust v0.19.3，structural containment + pre-flight gating：src/analyze/extract/semantic/model + skills/graphenium + contrib/harness-adapter——看 Rust 实现的结构约束引擎）
- eess / VGuard / archguardian：github.com/nielspeter/eess、npm @anthril/vguard、npm archguardian
- 本机骨架：`c:\Users\wumingwuyou\.claude\skills\gstack\freeze\bin\check-freeze.sh`
