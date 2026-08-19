---
type: log
---
# SpecCode 约束层开发日志

> 约束层（规则校验 + Agent 约束）的**开发记录**：版本工作日志、实测结果、里程碑状态。
> 设计见《SpecCode 约束层设计与开发.md》；技术设计 §3.3/§4.3/§4.5。

## 版本工作日志

### v1.0（2026-08-16）：M2 规则校验核心 完成

**范围**：规则引擎 + 基线 + 增量拦截（/api/check、/api/baseline、/api/rebase）+ 前端画布消费。

**实现**：
- spec-domain：
  - `arch.rs`（新建）architecture.yaml 加载器 → ArchModel（modules/components/relations/rules/exemptions）
  - `rule_engine/mod.rs`：`validate(modules, components, relations, rules, exemptions) -> ValidateResult`——GLOBAL DENY 聚合跨模块组件边（组件粒度违规）、LOCAL DENY 直接匹配、豁免判定前过滤、空规则守卫（warnings）、指纹键（`rule_fingerprint` FNV-1a）
  - `baseline/mod.rs`：Baseline（serde JSON）build/save/load/diff（New/Known 唯一键）+ resolved_count（store 自动缩水）
  - `ir/exemption.rs`（新建）依赖级豁免模型
- spec-server：
  - `api/mod.rs` 共享路径（root/default_arch/project_dir_of/default_baseline_for）
  - `api/check.rs`：`load_and_validate()` + `/api/check`（响应含 warnings/New/Known/resolved/baseline_commit）
  - `api/baseline.rs`（新建）：`/api/baseline`（建基线）+ `/api/rebase`（覆盖基线）
  - `git.rs`（新建）：is_repo / current_commit / changed_files（M4 预留）
  - `layout.rs` 改用共享路径
- apps/web：`api.ts` 增 fetchCheck/createBaseline/rebaseBaseline；`Canvas.tsx` **移除几何违规检测**，改服务端规则驱动（New 红 / Known 琥珀 + Baseline/Rebase 按钮）
- 文档：规则校验开发.md（后并入约束层设计）、技术设计 §4.3 定稿补充

**实测（Unibridge，layered，4 模块/24 组件/99 关系/58 规则）**：

| 步骤 | 结果 |
|---|---|
| 无基线 check | 9 new / 0 known |
| 建基线 | known_count=9，commit=606b39e |
| 建基线后 check | 0 new / 9 known（存量不阻断）|
| 注入反向边 c-5→c-24（domain→application）| 1 new / 9 known（命中 r-g-002 拦截）|
| rebase | known_count=10 / 0 new（收敛）|
| 删除注入边（修复）| 9 known / resolved 1（存量消化检出）|

规则驱动检测 = 前端几何检测 = **9 violations**（domain→application 8 + infrastructure→domain 1，均被 GLOBAL DENY 覆盖），验证组件粒度聚合语义正确。

**关键验证（设计定稿后）**：
- **豁免过滤**：豁免 c-14→c-9 → 8 违规（该边消失）→ 移除恢复 9 ✅
- **指纹变更**：改 r-g-001 description → c-14→c-9 变 NEW（规则语义变更触发再基线决策）→ 恢复归位 ✅
- 空规则守卫：引用未知模块 → warnings ✅
- 规则引擎测试 5 个全过；前端 tsc 通过；5186 画布 9 琥珀违规边 + Rebase 按钮，无 console 错误 ✅

**里程碑重排（v1.0 期间的决策）**：代码级增量检查**提前到 M3 前（M2.5）**——M3 语义规则需要代码级事实，此前排 M4 是纰漏。新顺序：M2 规约级（完成）→ M2.5 代码级增量 → M3 语义+豁免 → M4 CLI/CI。

### v1.1（2026-08-17）：Task A 规约检索内核 完成

**范围**：规约检索内核（file→module→相关规则 YAML 切片）+ guard-query CLI（开发者可见验证）。

**实现**：
- `spec-domain/src/retrieval.rs`（新建）：`resolve_component`（文件→组件：精确匹配 packages + 最长公共前缀回退）、`relevant_rules`（涉及模块的 GLOBAL + 涉及组件的 LOCAL）、`retrieve`、`serialize_slice`（YAML 原切片）
- `spec-domain/src/lib.rs` 导出 retrieval
- `spec-server/src/bin/guard-query.rs`（新建 CLI）：`guard-query --file <路径>` 打印 YAML 切片

**验证（三层，按开发要求）**：
- **① CLI 用户可见**：`guard-query --file .../domain/auth/AuthService.java` → module=domain(m-2) + 涉及 r-g-001/r-g-002 + 5 条 LOCAL ALLOW（r-l-023~027）
- **② 回归测试**：11 tests pass（精确匹配、LCP 回退、未知路径 None、rules/exemptions、切片序列化、指纹稳定）
- **③ 边界**：未知路径 → module: null（不崩溃）；未收录新文件 → LCP 回退到 domain/auth(c-3)

**关键决策**：检索返回 **architecture.yaml 原 YAML 切片**（不翻译成 markdown，agent/人共同消费）；"相关规则"含模块作为源和受保护目标两侧（r-g-001 对 domain 也相关）；前缀回退用**最长公共前缀**（LCP≥2）而非"package 严格更短"（类全名和 key 等长会失败）。

### v1.2（2026-08-17）：Task B1 代码级增量检查核心 完成

**范围**：guard-validate CLI（import 级违规判定）——M2.5 的 B1 阶段。tree-sitter 推迟（约束层验证有效后再升级）；B2（git diff 增量）、B3（五关系聚合/反绕过）待开发。

**实现**：
- `spec-scan::extract_imports`（正则，加 java 分支）：提取 import 类全名（Java 形式语法，确定性可靠）
- `retrieval::resolve_fqn`：类全名/包前缀 → 组件（精确 + 一方是另一方前缀的 LCP 回退，两条方向都算）
- `spec-domain/codecheck.rs`（新建）：`check_imports(arch, file_path, package_hint, imports)`——文件模块（路径解析 + package 兜底）→ 每条 import 目标模块 → 命中 GLOBAL DENY → 违规；同模块/未归属跳过
- `guard-validate` CLI：读文件 → 提取 imports + package → 判定 → 输出违规/通过

**验证（三层）**：
- **① CLI 可见**：造违规文件（/tmp，package 兜底解析）→ 检出 r-g-002；**真实 AuthService.java → 检出真实违规**（domain import application.shared.RateLimitService → r-g-002，对应 Unibridge 已知腐化）
- **② 回归测试**：16 tests pass（违规检出、正常放行、同模块跳过、未知目标跳过、package 兜底、检索系列）
- **③ 边界**：无 import → 通过；未知模块文件 → 返回空

**关键决策**：import 提取用**正则**（Java 形式语法，tree-sitter 推迟）；新文件模块归属用 **package 声明兜底**（不在源码树也能判）；判定只认 **GLOBAL DENY 规则**（与 M2 语义一致），同模块/未知目标跳过（不误报）。

### v1.3（2026-08-17）：Task C-I 批量完成

**范围**：引擎 v2、教、拦写中、拦写后、信号出口、语义 M3、时序统一——全部功能 MVP + 可见验证。

| 任务 | 交付 | 验证 |
|---|---|---|
| **C 引擎 v2** | `spec-domain/engine.rs`：ArchUnit 式 DSL（Selector + Condition + description；ModuleNotDependOn 黑名单 + ModuleOnlyDependOn 白名单）| 2 DSL 测试过（黑名单命中 + 白名单过滤）|
| **D 教** | `gen-teach-index`：rules-thin.yaml（模块表+约束）+ routes.yaml（意图→skill）+ CLAUDE.md @ 片段；CLAUDE.md 改用薄索引 | Unibridge 生成 4 模块 + 2 DENY + 56 ALLOW 注记 |
| **E 拦·写中** | `specguard-hook.py`（PreToolUse：读 JSON → 重建文件 → guard-validate → deny）+ settings.json 注册 | 违规 Write → deny JSON + exit 2；正常 → 放行 |
| **F 拦·写后** | `pre-commit.sh`（暂存区 .java → guard-validate → New 阻塞）| 暂存违规文件 → exit 1 + 详情 |
| **G 信号出口** | CodeViolation 加 `severity`（结构 DENY → CRITICAL 硬拦；语义 → WARNING 软）| 输出含 severity |
| **H 语义 M3** | `semantic` CLI：摄取 markdown → ID+标题+描述索引 + 关键词检索（embedding 待开源模型）| Unibridge API/TODO/README 摄取 3 条，检索"登录/IM"命中 |
| **I 时序统一** | 基线加 `events`（diff_events 生成 ADDED/REMOVED 变更事件，rebase 时保存，审计轨迹）| diff_events 单元测试过 |

**验证统计**：spec-domain 19 tests pass；guard-validate 检出真实违规（AuthService → r-g-002）。

**待开发（记录）**：B2 git diff 增量（**2026-08-17 验证确认必需**——冻结文件问题：hook 校验整文件导致含存量违规的文件不可编辑，需改为只判新增 New 违规、已知放行）、B3 五关系聚合/BFS 反绕过、H embedding 向量检索（开源模型）、语义→结构降维（LLM）。

### v1.4（2026-08-17）：Agent 全流程验证通过（d:\UnibridgeBackend 实测）

**背景**：约束层部署到 d:\UnibridgeBackend（真实开发项目，之前误装在 c: test copy）。CC 会话实测三场景。

**验证结果（全部通过）**：
| 场景 | 结果 |
|---|---|
| **教·检索**（有上下文）| Agent 读 architecture.yaml，正确映射 AuthService→domain/auth，识别 r-g-001/002、旧命名空间落 m-4 |
| **场景 A·首次合规**| domain/auth 加功能（能力在 application）→ Agent 主动选 Port/Adapter 守规，7 文件逐文件 guard-validate 0 violations |
| **场景 B·强制 deny**（有上下文）| Agent 先自行 guard-validate 验证 → 主动拒绝写（教 100% 首次合规）|
| **冷启动·无上下文**| 全新会话 → 教（先读约束）+ **拦真实触发**（Write 被 hook deny，文件未落盘）+ 自纠（下沉 CareerDataParser 到 domain + 同步规约 + 验证 0 violations）|

**关键确认**：
- **拦·写中在真实 Agent 流程中实际 deny 生效**（冷启动测试首次真实触发）
- **baseline 区分新旧**：Agent 正确区分存量已知违规（AuthService→RateLimitService）vs 新增违规（被拦）
- **架构师裁决/编辑流程**：Agent 修改 architecture.yaml + layout.yaml（c-1 移除、m-2 新增 c-25 shared）——画布确认/编辑流程有机发生

### v1.5（2026-08-17）：修复 + B2 diff 增量 完成

**修复**：
1. **specguard skill 过时引用**：rules-agent.md（废弃）→ rules-thin.yaml + guard-query 检索（c: + d: 双副本）
2. **B2 diff 增量（冻结文件问题解决）**：guard-validate 加 `--imports` 参数（只校验指定 import）；hook 改为 diff 新旧内容、只校验**新增 import**（new_imports − old_imports），存量已知违规不再重复拦截

**B2 验证（3 场景）**：
| 场景 | 结果 |
|---|---|
| 编辑含存量违规的 AuthService（没新增 import）| ✅ 放行（冻结文件修复）|
| 新 Write 引入违规 import | ✅ deny（新违规仍拦）|
| 编辑 AuthService 新增违规 import | ✅ deny（新增被拦，存量 RateLimitService 已知违规忽略）|

**场景 C（拦·写后 pre-commit）✅ 验证通过**（2026-08-17）：d: 暂存违规文件 → pre-commit exit 1 阻塞 + 详情。安装：`cp .speccode/hooks/pre-commit.sh .git/hooks/pre-commit` 后 git commit 自动触发。

**遗留**：guard-validate 默认 arch 在 d: 部署时指向 c: test copy（同 repo 同 spec，结果一致；若 d: 规约独立演化需 --arch 指定）。

**发现的问题**：
1. ~~冻结文件缺口~~（B2 已修复）
2. ~~specguard skill 过时引用~~（已修复）
3. guard-validate 默认 arch 在 d: 部署时指向 c: test copy（同 repo 同 spec，结果一致；若 d: 规约独立演化需 --arch 指定）。

**遗留验证**：场景 C（拦·写后 commit → pre-commit 拦截）。

### v1.6（2026-08-17）：生成链路 + 初始化命令 设计补充

**功能细节补充**（之前遗漏，已补入技术设计 §4.5）：

**各产物生成方式**：
| 产物 | 生成方式 | LLM |
|---|---|---|
| architecture.yaml | 内核恢复：gen-arch-llm（LLM）/ gen-arch（纯算法）| ✅ 恢复阶段 |
| rules-thin.yaml + routes.yaml | **确定性程序派生**：gen-teach-index（零 LLM，保证与规约一致）| ❌ |
| specguard SKILL.md | 手写模板（参考 gstack skill 模式）| ❌ |
| hook / settings.json / CLAUDE.md | 手写脚手架 | ❌ |

**关键原则**：薄索引是程序派生（YAML 单一真相源，永不与 architecture.yaml 漂移）；skill/hook 是手写模板（接入件）。

**初始化命令规划 `speccode init`**（待开发，参考 spec-kit specify init / OpenSpec openspec init；对外 CLI 命名 2026-08-17 定为 speccode 超命令，见 CLI 文档 §speccode 命令树规划）：
- `speccode init [--project <dir>] [--mode greenfield|brownfield]`
- 一步：生成薄索引 + 写 skill/hook/settings.json/CLAUDE.md @ + 安装 pre-commit
- 当前初始化手动（gen-teach-index 已实现，只生成薄索引；完整 init 待做）

### v1.7（2026-08-17）：speccode init 一步脚手架 + 对外 CLI 命名决策 完成

**命名决策**：对外 CLI 定名 **`speccode`** 品牌超命令（内部 skill/hook 文件名保留 specguard——局部命名空间无冲突）。`specguard` 名弃用——npm registry 已占用（HTTP 200）+ 至少 5 项目共享（通用包 `npx specguard init` 一字不差、@yupanzi/specguard 是与我们同构的直接同行）。确定性验证 `speccode`/`spec-code` npm+crates 双空闲。收编映射：guard-query→`speccode guard query` 等（渐进，不一步重构）。

**实现**：
- `spec-server/src/teach.rs`（新建）：薄索引/routes 确定性派生提取（**gen-teach-index 与 speccode init 共用**，零 LLM）
- `spec-server/src/bin/speccode.rs`（新建）：`speccode init`——`--project`/`--mode greenfield|brownfield`/`--bin-path`/`--dry-run`/`--force`
- `spec-server/templates/`（新建 6 文件）：SKILL.md / specguard-hook.py / pre-commit.sh / settings.json / claude-md.md / architecture-stub.yaml（`include_str!` 编译期嵌入，单 bin 自包含）
- `guard-validate` 小改：缺失 architecture.yaml → `spec: none` + violations 0 **no-op 放行**（greenfield 期 hook 不误拦）
- `gen-teach-index` 改为复用 teach（去重复逻辑）

**验证（九场景全过）**：
| 场景 | 结果 |
|---|---|
| greenfield dry-run | 预览 7 个写操作（占位规约 + 脚手架）|
| greenfield 执行 | 7 文件全生成，占位规约 project_id 正确，无占位符残留 |
| 幂等重跑 | 薄索引重派生 + 脚手架全 skip（--force 才覆盖）|
| brownfield 无规约 | 报错 exit 1（提示先恢复架构）|
| brownfield 完整 | 薄索引与 gen-teach-index 输出**逐字节一致** |
| guard-validate 无规约 | spec: none + violations 0 放行 |
| settings 合并 | 保留用户 Bash hook entry + 追加我们的 Edit\|Write entry（不覆盖）|
| pre-commit 保护 | 已存在非 SpecCode → 警告跳过，不覆盖用户 hook |
| 回归 | spec-domain 19 tests 全过 |

**设计约束**：include_str! 模板 + 生成时写 bin 路径（保留 `SPECCODE_GUARD_VALIDATE` 环境变量覆盖）；**幂等不覆盖用户文件**（settings 合并 / CLAUDE.md 追加 / pre-commit 保护）；脚手架已存在默认 skip（--force 覆盖）。

### v1.8（2026-08-17）：B3 五关系聚合（正则版）+ 方案 B 决策 完成

**背景**：B3 原规划 tree-sitter 五关系 + BFS 反绕过。评估后用户选**方案 B**：MVP 保持正则（tree-sitter 三待办 T1/T2/T3 打包成后续「扫描器统一优化」里程碑一次性修），B3 只做**可靠子集**。

**实现**：
- `spec-scan` 加 `extract_deps(content, lang)`（B3 正则版）：import + extends + implements + 全限定名引用（`(?:[a-z_$][\w$]*\.)+[A-Z][\w$]*(?:\.[A-Z][\w$]*)*`，过滤 import/package 行）+ `strip_java_lexicals`（注释/字符串/字符字面量剥离防误报）。**提取与判定分离**——后续 tree-sitter 只替换提取端。
- `spec-domain` `check_dependencies`：判定层（依赖目标集 → GLOBAL DENY），`check_imports` 改兼容薄封装（B1/B2 路径不破坏）。
- `guard-validate`：整文件模式改用 extract_deps + check_dependencies；`--imports`（B2 hook diff）保持。

**验证（6 场景全过）**：extends 全限定绕过 → r-g-002；implements 绕过 → r-g-002；注释里写 extends → 不误报；同模块 extends → 放行；AuthService 真实违规回归一致；B2 --imports 只查指定 import；spec-domain 19 tests 全过。

**方案 B 范围边界**：不做字段类型/calls（正则不可靠）；不做 BFS 传递闭包反绕过（需全量依赖图，单文件判定做不了，归扫描器里程碑）。MVP 不完美已记录 memory（tree-sitter 三待办打包）。

### v1.9（2026-08-17）：speccode eval 护栏评测 完成

**背景**：验证设计（Graphenium trust 借鉴）的收尾——把"约束是否拦住 Agent"的可自动化维度做成 CLI。真 Agent 维度（首次合规率/自纠率）需 agent 运行环境，不在本命令范围。

**实现**：
- `spec-server/src/eval.rs`（新建）：剧本模型（EvalScenario）+ 内置 demo 架构（layered + r-g-002）+ 内置剧本集（9 个：import/extends/implements/全限定名绕过 + 同模块/向下/注释/未知目标/无依赖边界）+ 驱动（复用 extract_deps + check_dependencies，**与真实 hook/pre-commit 同链路**）+ 指标（拦截率/泄露率/误拦率）+ markdown 报告
- `speccode.rs` 加 `eval` 子命令：`--arch`（缺省内置 demo）/`--scenarios`（外部 YAML）/`--report`
- lib.rs 导出 eval

**关键修复**：内置 demo 架构最初 components 放顶层被 parse_arch_yaml 静默忽略（ArchDoc 只接受 modules 嵌套 components）→ 组件空 → 全部泄露。改为嵌套结构后 9/9 全过。

**验证**：内置 demo 9/9 PASS（拦截 100%/泄露 0/误拦 0）；真实 Unibridge 架构 + 外部剧本 2/2 PASS（import-violation 拦截 r-g-002、注释不误报）；--report 文件生成；eval 2 单测（内置全过/无规则全泄露）+ spec-domain 19 回归全过。

### v1.10（2026-08-17）：speccode 子命令收编（转发） 完成

**背景**：兑现 CLI 命名决策（对外 CLI = `speccode` 品牌超命令）。现有 bin 保留（hook/pre-commit/脚本兼容），speccode 作为统一入口**转发**。

**实现**（speccode.rs 子命令树 + 转发器）：
- `speccode guard query|validate` → guard-query / guard-validate（参数透传）
- `speccode teach index` → gen-teach-index
- `speccode semantic index|search` → semantic（保留子命令）
- `speccode arch [--llm]` → gen-arch / gen-arch-llm
- `run_forward`：找同目录 bin（current_exe 同目录）→ Command 透传参数 → exit code 继承

**验证**：guard query 输出等同 guard-query（domain m-2）；guard validate 检出 r-g-002；teach index 生成 rules-thin+routes；semantic index/search 命中登录信号；arch 无参 → usage；eval 回归 9/9。

**设计**：转发是渐进收编第一步——现有 bin 不动（hook 调 guard-validate 不变），后续可逐个把转发换内联（不破坏入口）。

### v1.11（2026-08-17）：M3 豁免裁决闭环 完成

**背景**：约束层唯一出口缺失——pre-commit 阻塞后"由架构师裁决豁免（M3）"是空文案；且 codecheck（hook/pre-commit 判定路径）没接豁免（规约级 rule_engine 有，代码级没有）→ 架构师豁免了但 hook 还拦（不一致）。

**实现**：
- `arch.rs`：parse_exemptions_yaml（独立文件顶层数组）+ merge_exemptions + **load_arch_with_exemptions**（加载规约 + 合并同目录 exemptions.yaml）——guard-validate/eval/speccode 统一入口
- `codecheck.rs`：file_component（拿文件组件）+ **DENY 命中后豁免过滤**（组件对优先、模块对兜底，与 rule_engine 语义一致）
- `speccode guard exempt`：架构师写豁免（幂等 append + --list + --dry-run），写独立 exemptions.yaml（不动 architecture.yaml，避免破坏规约格式）
- guard-validate/eval 改用 load_arch_with_exemptions → **hook/pre-commit 自动尊重豁免**（无需改 hook）

**验证**：正确豁免 (c-3→c-1) → AuthService 违规消失（0 放行）；幂等提示已存在；--list 显示；spec-domain **22 tests**（新增豁免过滤 2 + load 合并 1）全过；eval 回归 9/9。

**关键坑**：测试初把豁免目标写错（c-24 vs 实际 c-1）导致"不生效"假象——guard query 确认 RateLimitService → c-1（shared-services），c-24 是"application 其余"。代码逻辑本身正确。

### v1.12（2026-08-17）：豁免裁决 Agent 闭环 完成（离线版 → Agent 交互版）

**背景**：v1.11 是架构师**事后手动**豁免（离线）。用户设想的闭环是设计文档 §2.4「交互期软升级 + 架构师裁决」：Agent 写中被拦 → 有理由就输出 → 交给开发者裁决 → 豁免落地 → 重试放行。

**实现**（hook 增强，三处：templates / c: test / d: 部署）：
- **deny 消息加豁免引导**：解析 guard-validate 违规的 from/to（模块 id）→ 拼豁免命令（推导 speccode 路径 = GUARD_VALIDATE 同目录；arch = 项目根 `.speccode/.architecture/architecture.yaml` 绝对路径）→ 提示"AskUserQuestion 将决定权交给开发者"
- **hook 传 `--arch` 给 guard-validate**：修复 d: 部署检查 c: 规约的问题——hook 现在检查**项目自己的**规约+豁免（豁免写在哪个项目，hook 就在哪个项目生效）

**Agent 闭环模拟（完整通过）**：违规 Write → hook deny（exit 2，消息含豁免命令）→ 跑豁免命令（Agent 拿 deny 消息直接可执行）→ 同一 Write 重试 → **放行**（exit 0）→ --list 确认 → 清理。

**闭环流程**：deny（写中检查）→ Agent 判断合理 → AskUserQuestion 交决定权 → 开发者同意 → Agent 跑豁免命令（带理由，SpecCode 记录 reason）→ 豁免落地 exemptions.yaml → 重试 Write → hook 尊重豁免放行。**Agent 理由不能自豁免**（命令由架构师批准后执行）。

### v1.13（2026-08-17）：豁免粒度精确化（组件级）+ 教补 ALLOW 语义

**背景**：Agent 闭环测试暴露两个问题——① Agent 用了**模块级豁免**（m-2→m-1），放行**整个 domain→application 方向**（连 AuthService 存量违规也被放行，约束层对该方向整体失效，过度授权）；② Agent 混淆"ALLOW 豁免候选"（r-l-*）与"真豁免"，以"方向与存量一致"为由判断不构成新增违规（错误——实测它确实被拦，靠豁免解决）。

**修复 1（风险最大，组件级豁免）**：
- `CodeViolation` 加 `from_comp`/`to_comp`（组件 id），check_dependencies 填充，serialize_violations 输出 `from_component:`/`to_component:`
- hook deny 解析组件 id → 豁免命令**组件级优先**（如 `--from c-3 --to c-1`），模块级兜底
- **验证**：组件级豁免 c-3→c-1 → AuthService（auth）放行，但 user 组件（c-11→c-1）**仍违规**——精确；对比模块级 m-2→m-1 放行全部。测试环境清理模块级豁免后恢复拦截。

**修复 2（教）**：SKILL.md（模板/c:/d:）加"**ALLOW 是豁免候选，不是豁免**：不压制违规，新增跨层依赖无论方向是否与存量一致都是新违规，走豁免裁决（AskUserQuestion 交决定权），不能以方向一致为由自行判断允许"。

**测试环境**：重跑 speccode init --force 同步 c: test（SKILL/hook 最新）；清理用户测试残留的模块级豁免 e-1。

### v1.14（2026-08-17）：扫描器统一优化里程碑 完成（T1/T2/T3 + BFS 闭包）

**背景**：一次性修复 tree-sitter 三待办 + BFS 传递闭包反绕过。共享一个 tree-sitter Java 提取器，提取/判定分离原则延续（只换提取端，判定层不动）。

**核心：tree-sitter Java 提取器**（`spec-scan/src/java_tree.rs`，tree-sitter 0.23 + tree-sitter-java）：
- `parse_java(source) → JavaRefs`：package/imports/types/extends/implements/type_refs（字段/局部变量/参数/返回类型）/calls（receiver）/identifiers
- AST 天然排除注释/字符串；scoped_type_identifier 只取最外层（防包前缀误抓）；原始类型/通配 import/static import 排除
- 6 单测全过

**T3（护栏完整性）**：`extract_deps` 改用 parse_java——**五关系完整**（import/extends/implements/字段类型/calls）。符号解析：full 直接用 / simple 查 import 映射 / 未 import 跳过。验证：**calls 静态调用、字段引用绕过检出**（正则版做不了）、B3 旧场景回归、eval 9/9。

**T1（结构逆向）**：`scan_lite` java 分支用 parse_java（对象发现 + 依赖提取）。验证：扫 Unibridge **267 对象 / 599 依赖** → 恢复 25 模块 / 167 组件 / 450 关系。

**BFS（借道反绕过）**：`guard-validate --project <root>`——scan_lite 全项目依赖图 → BFS 传递闭包 → 检出 ma 模块对象**间接**触达 mb（直接边由单文件拦，只报借道链）。验证：构造 domain→infrastructure→application 全链允许场景 → **检出 A→X→C 借道链**。

**T2（双份消除）**：spec-scan ScanResult 补 index + dep_pairs；**非 Java resolver 回流**（ts 相对路径/py 点转斜杠/go 前缀/cs，自 spec-eval，评估链路验证过的逻辑）；spec-eval 删 scan.rs，main.rs 用 spec_scan::scan（8 处）。**基准重跑**：PetClinic L2=55.0（与旧一致，证明没破坏）；Unibridge L2=76.4（旧 29.0，tree-sitter 依赖图更全 97.4% 覆盖，漂移方向合理）。

**回归**：workspace 测试全过（spec-scan 6 + spec-domain 22 + spec-server 23）；eval 9/9；guard-validate AuthService 检出 r-g-002；BFS 借道检出。

**范围外（待办记录）**：全语言 AST——ts/py/go/cs 各自 tree-sitter 扫描核，约束层扩展多语言护栏时做。

### v1.15（2026-08-18）：多语言 AST（Rust + TS）+ LLM 恢复 SpecCode 自身架构

**背景**：吃自己的狗粮——给 SpecCode 加 Rust + TS 的 tree-sitter AST 支持（对应全语言 AST 待办的 rust/ts 部分），用 gen-arch-llm 恢复 SpecCode 自身架构。

**多语言 AST 提取器**（参照 java_tree.rs 模式）：
- `rust_tree.rs`（parse_rust → RustRefs：uses/mods/types/type_refs/calls）+ `ts_tree.rs`（parse_ts → TsRefs：imports/types/extends/implements/calls）——各 4 单测 + java 6 = 14 tests 全过
- **坑**：tree-sitter-rust 0.24 与核心 0.23 ABI 不匹配（编译过但运行时 parse 全空）→ 降 0.23.3 修复

**scan_lite/extract_deps 集成**：lang_of 加 rs；extract_deps 分派 java/rs/ts（AST）；resolve_rust_imports（use 首段 → crate 目录，下划线→连字符映射，匹配 rel 任意路径段）。验证：扫 SpecCode **73 对象 / 393 依赖**（60 rs + 10 ts）。

**gen-arch-llm 增强**：加 `--excludes` 透传；role_of 增补 Rust/TS 命名惯例（Module/Engine/Algo/Layout/Check/UI/Component）；evidence `pkg_segments` 剥离 workspace 容器段（crates/apps）——让 top 段 = crate 名（2 → 8 顶层包，crate 间依赖进 top_deps）。

**LLM 恢复 SpecCode**（deepseek-v4-flash，roots=crates,apps/web/src，excludes=node_modules,target,dist,.claude）：
- 恢复出 crate 级架构：**首次 9 模块 modular-domains**（0 关系，证据未修复）；**证据修复后 4 模块 DDD-layered / 13 关系 / 17 规则**（依赖方向进入 prompt）
- **LLM 非确定性**：同 evidence 两次恢复 9 vs 4 模块（modular vs layered 两可）——歧义已标注待架构师裁决（LLM 黑盒固有）
- 产物：`SpecCode/.speccode/.architecture/architecture.yaml` + layout.yaml（SpecCode 自己管理自己架构）
- **API key 注入坑**：cmd.exe 输出含启动横幅（Bad Header）→ 改用 PowerShell 读 Machine 级环境变量

**回归**：workspace 测试全过；eval 9/9；guard-validate Java 路径（AuthService r-g-002）不受影响。

**全语言 AST 待办更新**：rust/ts 完成，**py/go/cs 剩**。

### v1.16（2026-08-18）：画布渲染 SpecCode 自身架构 + M3 可视化设计稿

**画布渲染 SpecCode（dogfooding）**：`api/mod.rs` 默认路径从 Unibridge 改为 **SpecCode 自身**（`root()/SpecCode/.speccode/...`）——画布 5186 渲染 SpecCode 恢复的架构（4 模块 DDD-layered：domain/infrastructure/application/presentation + 8 组件 + 13 边），M2 校验中枢同时检出 **12 new 违规**（SpecCode 用自己校验自己）。/browse 确认渲染 + 无 console 错误。

**M3 可视化设计稿（探讨稿，见《SpecCode M3 可视化前端开发.md》）**：技术设计 §5 最后一个缺口（画布确认/编辑 + YAML 双编辑 + 架构师裁决）。已定决策：
- **A1** 左右分栏（画布 + 右栏 Monaco 编辑器 / 裁决列表 tab + 顶部项目打开器）
- **B2 双向联动 + B2-1**：画布架构编辑（重命名 + 删除 + 归属移动）→ `POST /api/spec/edit` 服务端结构化改 architecture.yaml → 双向刷新；Monaco 保存带 hash 冲突检测（409 → 覆盖/重新加载）
- **C2** 侧栏裁决列表（违规 New + LOCAL ALLOW 候选 → 填 reason 豁免）——豁免裁决闭环的可视化落地
- **D 项目切换**：借鉴成熟 IDE（VS Code Open Recent）——项目 = 含 architecture.yaml 的目录，`/api/projects` + "打开项目"式切换
- **非核心**：`/api/guard`（retrieval HTTP）、Regenerate 确认、healthz 探活

**状态**：设计稿输出（未写代码），待用户探讨定稿后进入 Phase 1-5 开发。

### v1.17（2026-08-18）：M3 可视化前端 实现完成（MVP 基本完成）

**后端（Phase 1）**：
- `/api/spec` GET/PUT：读/写 architecture.yaml + hash（冲突检测：base_hash ≠ 当前 → conflict）
- `/api/spec/edit` POST：画布结构化编辑（rename/delete/move 组件/模块 → 服务端改规约 + 清理相关 relation/rule）
- `/api/exemptions` GET/PUT：豁免读写（`speccode guard exempt` HTTP 形态）
- `/api/projects` GET：扫描已知项目目录（SpecCode + test/*）——IDE Open Recent 式
- `/api/guard` GET：retrieval HTTP（文件 → 模块/规则/豁免 YAML 切片）
- `/api/check` 改用 `load_arch_with_exemptions`（豁免规约级生效）+ 响应附 `allow_candidates`
- layout/baseline 项目切换（resolve_arch_path，query 参数）

**前端（Phase 2-4）**：
- **dock 布局**：flexlayout-react（**dockview 8/7/6 API 不一致 → 换 flexlayout-react**）——左项目树 / 中画布+YAML / 右 Agent 对话+规则，tab 可拖拽停靠
- **Monaco 双编辑**：Editor 接入（加载/编辑/保存 + hash 冲突弹覆盖/重新加载），保存后 dispatch 'spec-saved' 全局刷新
- **画布编辑（B2）**：选中节点 → 重命名/删除（editSpec → 双向刷新）
- **项目切换（D）**：ProjectTree（fetchProjects 列表）→ 切换 → 'project-changed' → 画布/规则/编辑器 reload
- **规则编辑侧边栏（C）**：RulesPanel——违规 + ALLOW 候选 + 已豁免；候选 → 填 reason 豁免（写 exemptions.yaml）
- **Regenerate 确认**（Ctrl+R / 按钮）

**验证**：dock 5 视图渲染；画布 SpecCode 12 nodes（切 Unibridge → 28 nodes，**项目切换生效**）；无 console 错误；tsc 全过；后端 curl 全 API（spec/projects/check+候选/exemptions/guard）。**坑**：vite 依赖缓存 504 → 重启；browse daemon 不稳定 → disconnect 重连；React Flow 画布编辑交互 headless 验证受限（真实点击正常）。

**状态**：**MVP 基本完成**（M1-M5 核心功能：结构逆向/画布/校验/护栏/确认编辑）。待补：画布归属移动（B2 move 前端交互）、healthz 探活（fetchCheck 已推断离线）、`.specCode` 重命名（Phase 0 前置，未做）。

## 里程碑状态

| 里程碑 | 内容 | 状态 |
|---|---|---|
| M2 | 规则引擎 + 基线 + 增量拦截（规约级）| ✅ 完成（v1.0）|
| M2.5 | 代码级增量检查（/guard/validate）| 🔄 计划 |
| M3 | SEMANTIC 语义规则 + 豁免裁决闭环 | 📋 计划 |
| M4 | CLI/CI 出口 + git changed-file 增量 | 📋 计划 |

## 开发计划（2026-08-17，按依赖 + 时间/难度）

### 任务清单（依赖 · 难度 · 时间）

| # | 任务 | 依赖 | 难度 | 时间 |
|---|---|---|---|---|
| A | **规约检索内核**（file→module→YAML 切片）| 无（复用 arch.rs）| 🟢 低 | 1-2 天 |
| B | **M2.5 代码级增量**（/guard/validate）| 无（规格化：tree-sitter-java）| 🔴 高 | 3-5 天 |
| C | **引擎 v2**（ArchUnit DSL 重构）| 无（复用 M2 测试）| 🟠 中高 | 3-4 天 |
| D | **教**（薄索引+路由+skill+Pre-Edit 门禁）| A 检索内核 | 🟡 中 | 2-3 天 |
| E | **拦·写中**（PreToolUse hook）| B M2.5 | 🟡 中 | 1-2 天 |
| F | **拦·写后**（pre-commit/CI）| B M2.5 | 🟢 低中 | 1 天 |
| G | **信号出口**（Critical/Warning 分级+升级）| E/F | 🟡 中 | 2 天 |
| H | **语义端 M3**（SEMANTIC 规则+信号来源+知识库检索）| C 引擎 v2 | 🔴 高 | 1-2 周 |
| I | **时序统一**（delta 归档/事件日志）| H | 🟡 中 | 2-3 天 |

### 推荐执行顺序（三轨并行，总计约 3-5 周）

```
轨道 1 · quick wins（低难度，先行）
  A 检索内核（1-2天）→ D 教（2-3天）        ≈ 3-5 天
轨道 2 · 核心拦截链（M2.5 是大件先啃）
  B M2.5（3-5天）→ E 写中（1-2天）→ F 写后（1天）→ G 信号出口（2天）  ≈ 7-10 天
轨道 3 · 引擎/语义（独立可后置）
  C 引擎 v2（3-4天）→ H 语义 M3（1-2周）→ I 时序统一（2-3天）   ≈ 1.5-3 周
```

关键决策：B M2.5 是最大前置（写中/写后/语义全依赖）先开；A 与 B 有重叠（都做 file→module 映射，A 先热身、B 复用）；C 独立可用 M2 测试兜底；H 最贵放最后。

## 开发要求（开发者可见验证，2026-08-17）

> **每个功能交付必须包含一个"开发者可直接运行的验证手段"**——自动化测试（cargo test/curl）之外，必须有用户能亲眼确认功能生效的路径。防止自动化测试结果用户看不到、无法判断功能是否生效。

**要求**：
1. 每个开发任务交付一个 **CLI 命令 / 可视输出 / demo 页面**（如 `spec-server guard query --file X` 打印模块+相关规则；`guard validate --file X` 打印违规）。
2. 提供"**如何看效果**"的操作说明（跑哪条命令、预期输出是什么）。
3. 验证链路要能**肉眼确认**：输出的内容能反映功能真实生效（如打印出实际模块归属、实际规则、实际违规）。
4. 自动测试负责回归保障，CLI/可视验证负责用户确认——两者都做。

**已完成的 M2 对应验证手段**（作为范例）：`/api/check`（curl 可看）、5186 画布（视觉确认违规染色）、`cargo test -p spec-domain`（5 测试）。后续每个任务沿用此模式。
