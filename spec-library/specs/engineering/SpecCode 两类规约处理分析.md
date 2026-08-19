---
type: analysis
---
# SpecCode 两类规约处理分析（强结构型 × 强语义型 → 统一处理范式）

> 目标：按类型分析**强结构型**与**强语义型**两类规约的开源项目处理流程，找出各自的处理范式，再思考统一办法。
> 分析框架：每个项目对照「**结构化 → 关联 → 时序 → 消费**」四步（SpecCode 信号模型 §1.5 的定义）。
>
> 项目分组：
> - **强语义型**（主要内容语义，部分结构）：OpenSpec、spec-kit
> - **强结构型**（主要内容结构，部分语义）：C.A.S.A、Graphenium
> - **被动处理架构规约**（批处理，非运行时 harness）：ArchUnit

---

## 0. 术语：两类规约的定义

| | 强结构型（Strongly Structural）| 强语义型（Strongly Semantic）|
|---|---|---|
| 内容构成 | 主要结构 + 部分语义 | 主要语义 + 部分结构 |
| 例子 | 架构规约（模块/组件/关系/规则）| 产品/业务文档（需求/场景/成功标准）|
| 可确定性判定 | 高（结构可穷举）| 低（需语义理解）|
| 校验手段 | 确定性引擎 / 规则引擎 | LLM 判断 + 结构 lint |
| 演化形态 | 基线/冻结（技术债）| delta/归档（需求变更）|

---

## 第一部分：强语义型处理流程

### 1. OpenSpec（Fission-AI）

**定位**：人与 AI 之间的轻量规约层（behavior contract，行为规约）。只描述"系统应表现为什么"，不描述实现。

**处理流程（对照四步）**：

**① 结构化** ✅ 完整
- 语义单元：`## Purpose`（capability 语义签名）+ `### Requirement: <Name>`（**header 名 = 身份**，全局唯一）+ `#### Scenario: <Name>`（GIVEN/WHEN/THEN 可执行证据）+ RFC 2119 关键词（SHALL/MUST 词边界正则检测）
- 关键机制：**命名 header 当主键**（可 diff）、**场景骨架**（可转测试）、**强度词编码**（可正则匹配）
- 参考：`src/core/parsers/requirement-blocks.ts`、`requirement-text.ts`

**② 关联** ⚠️ 部分
- **文件路径即归属**：`specs/<capability-path>/spec.md`——requirement 属于哪个 capability 由文件系统决定，无显式引用图
- capability 可嵌套（`identity/user-auth`），归属是人工约定
- 跨仓库：store references（索引式，只存 id + 摘要，不内联内容）
- **无** 信号 ↔ 代码实体的运行时关联

**③ 时序** ✅ 完整
- 双区制：`specs/`（现状真相源）+ `changes/<name>/`（delta 提案）+ `archive/`（历史，日期前缀）
- **delta 四操作**：ADDED / MODIFIED / REMOVED / RENAMED（应用顺序固定：RENAMED→REMOVED→MODIFIED→ADDED）
- **MODIFIED 整块替换 + 场景丢失检测**：`findMissingCurrentScenarios`——改需求必须显式交代保留的场景，防静默丢细节（validate 与 archive 共用，杜绝分歧）
- 归档保留 proposal（From/To/**Reason**/Impact）——变更意图可追溯

**④ 消费** ⚠️ 部分
- 确定性：`openspec validate`（结构 lint：Zod schema + 命令式规则——SHALL/MUST 存在、场景存在、delta 冲突、场景丢失）
- LLM：`/opsx:verify`（Completeness/Correctness/Coherence 三维，**事后手动**、软、可跳过）
- **非** harness 按需检索 + 注入 + 拦

**四步完成度**：①③ 完整、④ 部分（LLM 事后）、② 仅文件路径容器。

---

### 2. spec-kit（GitHub 官方，Spec-Driven Development）

**定位**：SDD 工具包，"code serves specifications"（代码服务规约），spec 是唯一人维护的真相源。

**处理流程（对照四步）**：

**① 结构化** ✅ 完整
- 语义原子：User Scenarios（P1/P2/P3 优先级 + 独立可测 MVP 切片）+ Acceptance Scenarios（GIVEN/WHEN/THEN）+ Requirements（**FR-### 稳定 ID** + `System MUST`）+ Success Criteria（**SC-###** 可量化、技术无关）+ Edge Cases + Assumptions + **[NEEDS CLARIFICATION]** 标记（显式不确定性，禁默认猜测）
- 关键机制：**稳定 ID 体系**（FR/SC/US/AC/T 把散文语义变成可寻址节点，跨 spec/plan/tasks/converge 追溯的"把手"）；**模板即约束脚手架**（约束 LLM 产出）；WHAT/WHY 与 HOW 严格分离（tech-agnostic）
- 参考：`templates/spec-template.md`、`spec-driven.md`

**② 关联** ⚠️ 部分
- **两跳派生链**：spec（语义）→ plan/data-model/contracts（结构桥）→ tasks（可执行）→ 代码
- 映射规则显式定义："概念→数据模型、story→端点、验收场景→测试"（不靠 LLM 自由发挥）
- `source-ref` 追溯贯穿（tasks 带 `[US#]`、converge 带 FR/SC 引用）——代码每块可答"为什么存在"
- data-model/contracts 是"语义↔代码"的桥产物（同时引用语义 ID 和物理路径）
- **非** 运行时信号图（是过程级派生链，不是检索索引）

**③ 时序** ✅ 完整
- 三种持久化模型：Flow-back（随意改+调和）/ Flow-forward（不可变目录→版本血缘）/ **Living spec**（spec 是契约，plan/tasks 可再生成）
- **注意**：再生成是"命令重跑 + 约定"，**无自动同步引擎**；对策是 `rationale` 字段（防再生成丢决策依据）
- 变更闭环：改 spec → 重派生 → analyze gap → 实现 → converge

**④ 消费** ⚠️ 部分
- 确定性：结构 lint（ID 引用解析、覆盖率计数、模糊词命中、占位符残留）
- LLM：`/speckit.converge`（missing/partial/contradicts/unrequested 四类 gap，**append-only 非破坏性修订**）、`/speckit.analyze`（重复/歧义/术语漂移）
- **非** 运行时 harness 注入

**四步完成度**：①③ 完整、④ 部分（LLM 事后 + append-only）、② 过程级派生链。

---

## 第二部分：强结构型处理流程

### 3. C.A.S.A（aillom/casa）——spec-anchored 治理 harness（2026-08-16 源码深读）

**定位**：agent-native engineering control plane（"Write once. Adapt everywhere. Validate always"）。**注意：C.A.S.A 不是"架构约束引擎"**——它最强的约束来自 harness 层（protected-path 硬拦截 + 可执行 sensors + 相位门禁），而"架构边界/依赖方向/所有权"这些强结构型规约本身**全部是 Markdown 散文、靠人工/LLM eval 检查，没有机器可读 schema、没有自动 drift 执行器**。

**处理流程（对照四步）**：

**① 结构化** ★★★★☆ 高
- 三层混合：**YAML 元数据**（`casa.manifest.yaml`：`protected_paths` 通配符 + `governance` 布尔开关 + `risk_levels` + `context.budget`）+ **Markdown 散文**（kernel/standards、principles/architecture、SKILL 里的依赖方向规则）+ **JSON 注册表**（code-intelligence：symbols/dependency-graph/api-surface）
- **关键缺口**：架构边界/依赖方向/所有权**无机器可读 schema**——`dependency-graph.json` 已生成（含 from→to 边）但**没有任何代码消费它执行依赖方向约束**（"生成了图，靠人看"）

**② 关联** ★★☆☆☆ 半
- **有**：自动 repo map（`casa context build` 正则扫源码→符号/边/API 面）+ `repomap.lock.json` sha256 digest 保鲜 + **protected-path 硬拦截**（PreToolUse guard 读 protected_paths，命中 exit 2）+ sensors 按 `when` glob 匹配 git 变更文件 + post-edit 单文件传感器
- **缺**：无"规约→代码"的自动 drift 执行器——`architecture-drift.eval.md` 是人工/LLM 判定，架构边界 drift 检测是空白的

**③ 时序** ★★★☆☆ 中
- **有**：spec 相位门禁（draft→ready + 占位符阻塞 + EARS/AC 校验）+ mission 状态机 + 证据账本 + 职责分离 + `schema_version`/`casa migrate`（overlay 迁移）+ 生成物 sha256 防漂移 + modernization baselining playbook
- **缺**：quality-gates 文件**无版本号**（"versioned" 名不副实）；无规约基线冻结/增量违规账本；roadmap 自认 **Inverse drift**（.casa 随代码反向同步）未解决

**④ 消费** ★★★★★ 最高（系统工程化最完整）
- **多 agent adapter 编译**（`.casa` Core → AGENTS.md / `.claude/settings.json` deny-first + PreToolUse/PostToolUse hooks / `.codex/skills` / `.cursor/rules`，sha256 防漂移，禁手改生成物）——这正是我们"CC+Codex 双格式"要学的
- **context 预算分层**（always/on-demand/reference 三层 + volatile lint）+ **IDF 打分 context pack**（`casa context pack` 自动挑匹配 policies/gates + repo-map 切片）+ CI `npm run check`/`casa verify` + doctor 全套断言 + MCP server

**四步完成度**：**①（散文形式）高 + ④ 极高**；② 半自动（repo map/路径/传感器，**真正架构 drift 检测空白**）；③ 有工作单元生命周期但**无规约版本化闭环**。

**对 SpecCode 的直接启示**：
1. **强结构型规约必须机器可读**——C.A.S.A 把依赖方向写成 SKILL 散文 = 不可执行；SpecCode 应给规约定义 schema，并让 dependency-graph 这类产物**真的被边界校验器消费**（C.A.S.A 停在这一步）。
2. **硬约束放 harness 层**——protected_paths → deny-first permissions + PreToolUse guard 是唯一 agent 无法绕过的执行点，值得照搬。
3. **时序需要规约本身的版本号**——C.A.S.A 的 schema_version 是给 overlay 的，给架构规约做冻结基线/增量违规账本仍是空白 = **SpecCode 可补位**（正是我们 ③时序差异化）。

### 4. Graphenium（lambda-alpha-labs，Rust v0.19.3）——结构约束引擎（2026-08-16 源码深读）

**定位**：本地离线的"预飞门禁 + 架构外部关卡"。**核心卖点："外部治理"**——把架构约束从 LLM 上下文（会被长会话挤掉）中拿出来，编译成**独立于上下文的确定性契约**。Rust 实现，和 SpecCode 同语言。

**处理流程（对照四步）**：

**① 结构化** ✅ 高
- **`.graphenium/policy.json` 声明式 JSON schema**（`src/policy.rs`），三种规则：`forbidden_dependency`（from_pattern→to_pattern，glob）/ `strict_layering`（layers 数组，i 只可依赖 i+1..n）/ `banned_symbol`（拒绝标识符）
- **strict_layering 用嵌入式 Datalog 求解器**（`src/analyze/query.rs` + `stdlib.dl`）以不动点闭包**证明多跳传递绕路**——超越单跳静态 lint（`bypasses_layer`/`circular_dependency`/`depends_transitive` 规则）
- 另有图"信任质量"门禁（MinResolution/MaxAmbiguous/MaxUnresolved/MinCallResolution）
- **缺**：无规则版本化/组合语法（无 AND/OR、无变量层）

**② 关联** ✅ 高（最完整的一条链）
- tree-sitter 各语言提取（`src/extract`，Python/JS/TS/Java/C/C++/C#/Rust/Go）→ **Stack Graphs 跨文件解析**（`src/resolver.rs`）→ LLM 语义层（`src/semantic`，产出 INFERRED/AMBIGUOUS 证据，与 AST 的 EXTRACTED 严格区分）→ **统一图模型**（`src/model`，含 confidence/resolution_status/**plan_id**）→ Louvain 社区 + surprise/god 分析
- 规约 ↔ 代码关联 = **glob 路径模式 ↔ node.source_file**，比对在符号-符号边粒度
- **关键亮点：`plan_id` 把"虚拟计划（plan_id=Some）"与"物理事实（plan_id=None）"共存于同一图**——预飞与事后审计共用一套结构

**③ 时序** ⚠️ 中（最大短板，但有亮点）
- **有**：基线质量门禁（`--min-resolution/--max-ambiguous`）、增量重建（manifest 哈希）、快照（`gm snapshot`）+ `gm diff --review-plan` 增量审计、**ΔQ 相对基线门禁**（`src/analyze/delta.rs`：基线 = 物理子图，虚拟 = 物理 + 计划，ΔQ = Q_virtual − Q_baseline ≥ -0.02 通过——**天然接受存量复杂度，只拦 agent 计划新增的拓扑侵蚀**）
- **缺**：`gm gate --diff` 声明未实现；快照只是整图点拷贝，无版本化/时间线；**无违规台账/存量-新增独立记账**（存量违规只靠整体阈值兜底）；无真正 freeze（基线靠运行前手动 snapshot）

**④ 消费** ✅ 高
- MCP stdio 服务器（`src/serve/handlers.rs`，30+ 工具）+ **Claude Code skill**（`skills/graphenium/SKILL.md`：握手规则 + Design-then-Verify 工作流 + Datalog 查询指南 + 信任感知策略）+ 嵌入式 harness 适配器（`contrib/harness-adapter`）+ staleness guard（`freshness.rs`）+ **7 类检查点**（add_planned_symbol 预飞钩子 / validate_plan / evaluate_delta_gate / gm check --delta / gm check --plan / agent_change_gate / CI-PR）
- **缺**：项目自身 CI 未接线 gm 门禁；无上下文瘦身策略（工具返回纯文本）

**四步完成度**：**①②④ 高且机制扎实**；**③ 时序是短板**（有 ΔQ 相对基线增量拦截的亮点，但快照浅、无违规台账、无版本化）。

**对 SpecCode 的直接启示**：
1. **`policy.json` 三规则声明式 schema + Datalog 传递闭包证明**——我们 M2.5 代码级增量可以借鉴（依赖图 + 传递绕路检测，正好补白名单专题要的"绕过"检测）。
2. **plan_id 虚拟计划 vs 物理事实共存一图**——预飞 + 事后审计共用一套结构，优雅。
3. **多检查点消费分层**（MCP 钩子 + CLI + CI/pre-commit）——和我们四步闭环的"拦·写中/拦·写后"同构。
4. **最需要补强的正是时序层**（基线版本化、存量/新增违规显式分离与记账）——**再次印证 SpecCode 的 ③时序差异化**。

---

## 第三部分：被动处理架构规约

### 5. ArchUnit（TNG，Java）

**定位**：架构约束引擎，**批处理**（对 Java 字节码做全量校验），非运行时 harness。是最成熟的结构约束校验器，但**不接入 agent 运行时**。

**处理流程（对照四步）**：

**① 结构化** ✅ 完整
- 规则模型 = **选择（ClassesTransformer）+ 判定（ArchCondition）+ 描述 + 自由文本** 四层正交
- 谓词库（依赖/命名/注解/位置）+ 架构级（layeredArchitecture/onion/slices/modules/PlantUML）+ 自定义 ArchCondition（init/check/finish 跨对象聚合）
- **语义规则全部降维成确定性谓词**（命名约定/注解规则/自定义条件），无 LLM

**② 关联** ✅ 完整（静态）
- 直接作用在**字节码模型**（JavaClass/JavaMethod/JavaField/Dependency）——规约谓词 ↔ 代码类/包/依赖直接绑定
- 违规粒度 = **每个依赖边一条**（`Dependency` 作为 correspondingObject）

**③ 时序** ✅ 完整（冻结）
- **FreezingArchRule**：首次运行写 store（建基线）→ 存量违规仍检测但不失败、新增失败 → store 自动缩水（修复即移除、回归重新拦截）→ refreeze 显式再基线
- store 是纯文本行（含 `(File.java:line)`），入 VCS 用 diff 当消债进度；`allowStoreCreation=false`/`allowStoreUpdate` CI 开关
- 匹配 = 文本归一化（忽略行号/$N，保留文件名）

**④ 消费** ❌ 无运行时 harness
- **批处理**：规则对全量字节码 evaluate → FailureReport。无按需检索、无 agent 上下文注入、无 hook 集成
- 消费是"CI/测试里跑一下"，不是"agent 写码时喂信号"

**四步完成度**：①②③ 完整（批处理形态）、④ 无（非 harness）。**它证明了结构约束的确定性引擎 + 冻结基线是成熟可用的，但缺"运行时消费"这一环——这正是 SpecCode 的差异化。**

#### 5.1 语义→结构降维的详细机制（2026-08-17 深读）

**四元组骨架**：每条自然语言规则可规范化为 `(对象域, 布尔谓词, 组合子, 自描述串)`——ArchUnit 证明这个骨架能覆盖绝大多数静态架构语义：
1. **选对象域**：`classes()/noFields()/noCodeUnits()` → ClassesTransformer 把字节码变成 domain 对象（JavaClass/JavaAccess/Dependency，含继承/调用图/注解）
2. **筛对象集**：`that(DescribedPredicate)` 谓词过滤候选集
3. **选条件**：`should(ArchCondition)`——`ConditionByPredicate`（谓词即条件）或手写 ArchCondition
4. **组合**：`and/or/never/not`（JoinCondition 事件级组合、NeverCondition 事件翻转）
5. **自描述**：谓词构造时携带 `String.format` 描述；事件消息 = `对象描述 + "does not..." + 谓词描述 + " in (File.java:line)"`——**一条语义规则最终变成「描述字符串 + 布尔函数 + 位置集合」三件套**

**语义编码三手段**：
- **命名约定谓词**（`haveNameMatching(regex)`）：正则编译一次（构建期），测试期 `Matcher.matches()` 全串匹配——"类名必须遵守 Foo 前缀"压成 `boolean + String`
- **注解规则**（最强）：注解双角色——**约束对象**（`isAnnotatedWith` 筛选）+ **规则数据**（`getAnnotation()` 读成员值做依赖白名单，如 `modules().definedByAnnotation` + AnnotationDescriptor）。**语义先"沉淀"到源码注解（谁标注谁就是什么），检查时确定性读取**——比 LLM 生成规则更稳，注解值是人工验证过的结构化数据
- **自定义 ArchCondition（init/check/finish 三阶段）**：处理"无法一阶表达"的语义——`init` 跨对象预计算（如测试类同包：两次 groupingBy + 逐对象 O(1) 查表）、`check` 逐对象（如"只能被 @Secured 方法访问"：遍历 access 测谓词）、`finish` 跨对象聚合（如"总元素数区间"：check 只收集、finish 判）

**降维失败边界（要显式声明）**：跨对象/全集语义（→init/finish）、需注解成员值（→getAnnotation）、继承/多态失真（import 不全会漏判）、运行时/行为语义（代理绕过、反射——静态看不到）、`@Retention(SOURCE)` 注解（编译期消失，ArchUnit 显式拒绝）。**本质：降维必须落到"字节码可观察的结构关系"上。**

#### 5.2 时序（冻结基线）的详细机制与启示（2026-08-17 深读）

**FreezingArchRule evaluate 流程**：
1. `store.initialize` 读配置 → `delegate.evaluate` 跑全部违规
2. 首次 或 `refreeze=true` → `storeViolationsAndReturnSuccess`（当前违规写盘 + 返回空违规，必然通过 = 建基线）
3. 有基线 → `CategorizedViolations` 分类：**贪心一对一匹配**（每当前违规行认领一条旧违规，stored 只消费一次）→ 剩余 stored = solved（已修复）→ **store 自动缩水** → `filterOutKnownViolations`（已知违规滤除，剩下 = 新增违规，让规则失败）

**存储**：`stored.rules` 索引（key=规则描述文本，value=UUID 文件名）+ 每规则一个文本文件每行一条违规（含 `(File.java:line)`）。**存文本行而非结构化键的原因**：违规本身就是自描述扁平文本行，直接复用无需新 schema；代价是没有 from/to 结构化键，只能靠文本 matcher 近似判同一性。

**Fuzzy matcher**：忽略 `:N)`（行号）和 `$N`（匿名类/lambda 编号），保留文件名和描述文本。解决行号漂移下的基线稳定；**牺牲**：重构改名/描述变化 → 旧基线匹配不上 → 误报新增违规。

**CI 开关**：`allowStoreCreation=false`（默认，CI 不能静默建空基线全绿）+ `allowStoreUpdate`（CI 设 false → 只读比对，不偷偷改基线）。**"首次创建受控、后续写入受控"。**

**缺陷（SpecCode 要修的三点）**：
1. 规则键 = 描述文本 → **规则逻辑变但描述没变时沿用旧基线**；描述变则当作全新规则（旧 store 孤儿残留）——无规则版本概念
2. 文本匹配重构时误报（改名/提取方法全变新增）
3. 无结构化 (ruleId, from, to) 键 → 无法区分"同一 from→to 的不同违规类型"

**对 SpecCode 的启示**：
- **结构化键优于文本行**：`ruleId+指纹+from+to` 天然解决 ArchUnit 最痛三点（指纹感知语义变化、from/to 结构化定位、无孤儿 store）
- **基线匹配 = 集合差**：结构化键下贪心文本匹配退化为 `当前违规集 − 基线集`，可精确到"同一 from→to 的违规类型变化"
- **抄**：store 自动缩水 + 回归重新拦截 + CI 只读双开关
- **修**：指纹排除行号/编译器编号（对应 Fuzzy 的 `:N)`/`$N`）；ruleId 带语义版本，规则逻辑变更时 bump 触发显式 refreeze（而非静默沿用旧基线）

---

## 第四部分：统一处理规约范式（2026-08-17 推导，5 项目分析完成）

**核心命题：所有信号 = 稳定 ID + 可判定壳 + 自由核，走同一管线。**

```
Signal {
  id: 稳定标识（结构 ruleId / 语义 FR-ID）
  归属: 模块/组件/需求容器（图绑定 / ID 锚点）
  壳: 可确定性判定的部分（结构 from/to；语义 MUST+场景+优先级）
  核: 自由语义（结构 description/reason；语义 prose/context）
  组合: and/or/not（统一组合子，ArchUnit 四元组骨架）
  自描述: description/reason（进报告/注入）
}
```

| 四步 | 结构端（架构）| 语义端（ADR/需求）| 统一 |
|---|---|---|---|
| **① 结构化** | from/to + description | ID + MUST + 场景 + prose | **壳 + 核**（可判定壳 + 自由核）|
| **② 关联** | 图绑定（依赖/from/to）| ID 锚点 + **FTS5/grep 确定性检索**（~~向量检索~~——2026-08-19 定稿不引入 RAG，见规约库设计 §3.8）| **归属解析**（信号↔代码）|
| **③ 时序** | 基线 diff（ruleId+指纹+from+to）| delta 归档（ADDED/MODIFIED/REMOVED）| **事件日志**（变更事件 + 时间）|
| **④ 消费** | 确定性引擎（拦）| 检索注入（教）+ LLM（真值）| **三级 + 教拦分离**|

**四条统一原则**：
1. **壳 + 核**：两端信号同构（可判定壳 + 自由核），四元组骨架统一（ArchUnit 证明）
2. **降维优先**：语义先结构化（注解/命名/谓词），真剩的才 LLM
3. **教拦分离**：概率性只进教（检索注入）、确定性才进拦（引擎/门禁）
4. **时序统一**：基线 diff = delta 归档 = **事件日志**（变更事件 + 时间）

**推导依据（5 项目四步完成度）**：
- 强语义型（OpenSpec/spec-kit）：证明 ① 壳（ID+MUST+场景）与 ③ 时序（delta 归档）；④ 消费只有 LLM 事后（软）
- 强结构型（ArchUnit/C.A.S.A/Graphenium）：证明 ① 壳（from/to/谓词）与 ④ 消费（硬门禁/适配器）；C.A.S.A/Graphenium 缺 ③ 时序，ArchUnit 有但存文本行有缺陷
- **两端互补合流**：语义端补上结构端的 ④ 消费，结构端补上语义端的 ③ 时序（SpecCode 的 `ruleId+指纹+from+to` 已修掉 ArchUnit 文本键缺陷）

---

## 下一步计划（2026-08-17，已完成 ✅）

~~统一处理范式推导前的最后两块拼图 = 深挖 ArchUnit 的两个机制：~~ **已完成（2026-08-17 定稿）**：
1. **语义→结构降维（ArchUnit 四元组骨架）**：命名约定谓词 / 注解规则 / 自定义 ArchCondition——已并入第五部分 §5.1，作为语义端"可否结构化筛选"的落地依据（→ 规约库软约束轨道 + 语义→结构降维）。
2. **时序（ArchUnit 冻结基线）**：FreezingArchRule + ViolationStore + 文本归一化匹配 + CI 开关——已并入 §5.2，对照 `ruleId+指纹+from+to` 基线改进（指纹键解决语义变化盲区）。

> 统一处理规约范式已在第四部分推导完成（强结构型 + 强语义型合流）。本节的深挖任务均已落地，作为规约库设计（《SpecCode 规约库设计.md》）的推导来源。

## 第五部分：MVP 架构规约实现的核心设计参考（ArchUnit × Graphenium，2026-08-17）

> **已实现（2026-08-17-19）**：本部分作为实现依据已落地——Graphenium 的 import 精确提取思路用于 M2.5 `/guard/validate`（代码级增量检查）、ArchUnit 四元组骨架用于引擎 v2（规则 DSL + 冻结基线）。现为历史参考，实现状态见《SpecCode 约束层设计与开发.md》§7。

**判断**：Graphenium 和 ArchUnit 完成度高，对 MVP 架构规约实现参考价值极高——**Graphenium 管"代码级依赖提取 + 策略检查"（M2.5 增量检查），ArchUnit 管"规则引擎 DSL + 冻结基线"（引擎 v2 + 时序）**。

### MVP 组件 → 核心设计映射

| MVP 组件 | 借自 | 核心设计 |
|---|---|---|
| **规则引擎 v2**（selector+condition DSL）| ArchUnit | 四元组骨架 + 谓词/条件库 + init/check/finish 三阶段（§5.1）|
| **时序（基线）** | ArchUnit freeze + 我们的指纹键 | 冻结/store 缩水/CI 开关（§5.2，M2 已实现 + 指纹键改进）|
| **代码级增量检查**（/guard/validate）| Graphenium | 代码依赖提取 + policy 检查 + 增量重建（深挖中）|
| **分层校验 + 反绕过** | Graphenium strict_layering | Datalog 传递闭包证明（白名单专题要的"绕过"检测）|
| **预飞计划校验** | Graphenium plan_id | 虚拟计划 vs 物理事实共存一图 |

### ArchUnit 核心设计（已有深料，§5.1/§5.2）
- **规则引擎**：选择（selector）+ 判定（condition）+ 描述三件套；谓词即条件 / 自定义 ArchCondition（init/check/finish）；and/or/never 组合；自描述贯穿
- **冻结基线**：首次冻结 / 贪心匹配 / store 自动缩水 / CI 双开关——已被我们的 `ruleId+指纹+from+to` 吸收并改进

### Graphenium 核心设计（2026-08-17 深挖完成）

**代码依赖提取（src/extract）**：
- **Java import 级提取可直接照搬**（`import_handlers.rs::java_import`）：tree-sitter 只匹配 `import_declaration`，取 `scoped_identifier`/`identifier` 全文（全限定类名），`trim_end_matches(".*")`，`make_id` 归一化（`com.example.Foo` → `com_example_foo`，幂等）
- `emit_import`（L39-65）：**占位节点 + last-write-wins 绑定**——import 目标先插占位节点（单文件不悬空），build 阶段目标文件真实节点覆盖占位节点 → import 边自然绑定
- 跨文件 calls 解析（`resolve_cross_file_calls`）：**同语言过滤 + 仅唯一候选才绑定 + confidence 从 EXTRACTED 降为 INFERRED**——"非唯一候选绝不绑定，宁可漏报不可误报"（信任语义）

**策略检查（src/harness.rs + src/policy.rs）**：
- `forbidden_dependency`：`globset` 编译 from/to_pattern，匹配边的 source/target **文件路径**（`globset::Glob + compile_matcher`，纯边级判定不依赖图）
- `strict_layering`：直接边检查（from=layers[i], to=layers[j<i] → 违规）+ **Datalog 传递绕路证明**（`check_transitive_violations_with_datalog`）
- **"反绕过"规则模板**（`stdlib.dl::bypasses_layer`）：
  ```
  bypasses_layer(X,Y,Z) :- depends_transitive(X,Z), node(Y,...), not depends_transitive(X,Y)
  ```
  = "X 传递依赖 Z，但不经过允许的中间层 Y"——白名单专题的精确定义
- **依赖五关系聚合**：`calls/imports/inherits/implements/contains` 统一投影成 `depends_on`——分层校验必须基于合并后的依赖，否则只查 imports 漏掉继承/调用绕层

**增量（src/cache + src/model/graph.rs）**：
- 双向 import 索引（`manifest.rs`：`file→imports` + `imported_by` 反向表）+ `invalidation_set` = 变更文件 + 直接 import 它的文件
- 单文件外科式更新（`replace_file_extraction`）：按 `source_file` 整组删旧边再插入 + `rebuild_id_index()`（petgraph swap-remove 移位后必须重建索引）
- 变化 <5% 只写增量、≥5% 才全量重算（`watch.rs` 阈值）

### 对 SpecCode M2.5 的映射建议（Graphenium 深挖直接产出）

1. **不要完整升级 tree-sitter + 跨文件解析**——只需 **import 声明精确解析**（Java：tree-sitter 只匹配 import_declaration → 全限定类名 → 最长包前缀匹配模块白名单 → glob 判定）。`emit_import` 的占位节点 + `make_id` 归一化可直接落地
2. **diff 范围控制（比 Graphenium 更轻）**：只对 **git diff 新增/修改的 import 行**提取依赖（Graphenium 整文件重扫，我们能更轻）；未变更行跳过
3. **调用级不做**（除非未来要 banned API 调用检测；且要保留"非唯一候选绝不绑定"信任语义）
4. **分层反绕过：不引入 Datalog**，用等价 **BFS 传递闭包**（`depends_transitive` 规则展开），只对**变更文件的 diff 新依赖**做闭包查询（控制爆炸，Graphenium 是全图节点对组合 O(n×m)）；先做**五关系聚合**防漏绕层
5. **增量：双向 import 索引**（file→imports + imported_by）持久化，避免全库重扫；变更文件旧依赖边**整组删再插**（防陈旧残留误报）
6. **不搬**：Salsa 增量引擎（单文件校验过度设计）、ΔQ 模块度门禁（Louvain 软性信号，非确定性违规判定；若未来做 /guard/plan 变更规划预览再考虑）

## 附：参考来源

- OpenSpec / spec-kit：开源项目参考/OpenSpec-main、spec-kit-main（本地）
- C.A.S.A：开源项目参考/casa（本地，2026-08-16 克隆，分析中）
- Graphenium：开源项目参考/Graphenium（本地，2026-08-16 克隆，分析中）
- ArchUnit：开源项目参考/ArchUnit-main（本地）
