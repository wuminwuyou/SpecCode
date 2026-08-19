---
type: guide
---
# SpecCode CLI 使用文档

> SpecCode 内核/服务层命令行工具。对应《SpecCode 约束层设计与开发.md》（结构逆向、规则校验、规约检索）。
> 所有命令在 **ArchitectPilot 根目录**下运行（默认规约路径相对它）。

## 构建

```bash
cd SpecCode && cargo build -p spec-server
```

产物在 `SpecCode/target/debug/`（release 用 `cargo build --release` → `target/release/`）。
以下命令用 `SpecCode/target/debug/<命令>` 表示；可把 `SpecCode/target/debug` 加入 PATH 后直接用 `<命令>`。

## 命令总览

| 命令 | 用途 | 输入 | 产出 |
|---|---|---|---|
| `gen-arch` | 纯算法结构逆向 | 项目源码根 | architecture.yaml |
| `gen-arch-llm` | LLM 结构逆向 | 项目源码根 + API key | architecture.yaml + layout.yaml |
| `gen-rules-agent` ⚠️ | 生成规则上下文（**已废弃**，见下）| architecture.yaml | rules-agent.md |
| `guard-query` | 规约检索（文件→模块→规则）| 文件路径 | YAML 切片 |
| `guard-validate` | 代码级增量检查（文件→违规）| 文件路径 | 违规列表/通过 |
| `gen-teach-index` | 生成教薄索引（模块+约束+路由）| architecture.yaml | rules-thin.yaml + routes.yaml |
| `semantic` | 语义信号摄取 + 关键词检索（M3）| 文档目录 | semantic.yaml + 检索命中 |
| `speccode init` | 约束层一步脚手架（薄索引+skill/hook/settings/CLAUDE.md+pre-commit）| 项目根 | 脚手架 + rules-thin.yaml + routes.yaml |
| `speccode eval` | 护栏评测（剧本集 → 拦截率/泄露率/误拦率）| 架构 + 剧本（可选）| markdown 报告 |

---

> ⚠️ **对外 CLI 命名决策（2026-08-17）**：新命令统一用 **`speccode`** 品牌超命令（如 `speccode init`）。`specguard` 名弃用——npm 已被 5+ 项目占用（含同行 @yupanzi/specguard、通用包 `npx specguard init` 一字不差）。**内部 skill/hook 文件名保留 specguard**（局部命名空间无冲突）。现有 bin 渐进收编为子命令，见文末「speccode 命令树规划」。

## 1. gen-arch —— 纯算法结构逆向（模式 A）

**用途**：用纯算法（零 LLM）恢复项目架构，产出架构规约 architecture.yaml。

```
用法: gen-arch <source_root> [--output <path>] [--roots r1,r2]
```

| 参数 | 必填 | 说明 |
|---|---|---|
| `<source_root>` | ✅ | 项目根目录（自动探测 `src/main/java`、`java`、`src`、`app`）|
| `--output` | ❌ | 规约输出路径（默认 `<source_root>/.speccode/.architecture/architecture.yaml`）|
| `--roots` | ❌ | 源码根列表（逗号分隔），如 `--roots src/main/java` |

**示例**：
```bash
# 恢复 Unibridge（指定 roots 避免扫进 src/test）
SpecCode/target/debug/gen-arch.exe "test/UnibridgeBackend" --roots "src/main/java"
```

**产出**：architecture.yaml（modules/components/relations/rules，`system.type` 硬编码"单体"——纯算法不判架构类型）。

---

## 2. gen-arch-llm —— LLM 结构逆向（模式 B）

**用途**：LLM 版结构逆向，产出架构规约 + 布局。架构类型（layered/modular-domains 等）+ 歧义标记由 LLM 判断。

```
用法: gen-arch-llm <source_root> [--output <path>] [--layout <path>] [--roots r1,r2] [--api-key KEY]
```

| 参数 | 必填 | 说明 |
|---|---|---|
| `<source_root>` | ✅ | 项目根目录 |
| `--output` | ❌ | 规约输出路径（默认 `.speccode/.architecture/architecture.yaml`）|
| `--layout` | ❌ | 布局输出路径（默认 `.speccode/.architecture/layout.yaml`）|
| `--roots` | ❌ | 源码根列表 |
| `--excludes` | ❌ | 排除前缀（逗号分隔，如 `node_modules,target,dist`）|
| `--api-key` | ❌ | DeepSeek API key（默认读环境变量 `DEEPSEEK_API_KEY`）|

**示例**：
```bash
# LLM 恢复 Unibridge（指定 roots，显式传 API key）
SpecCode/target/debug/gen-arch-llm.exe "test/UnibridgeBackend" --roots "src/main/java" --api-key "sk-xxx"

# LLM 恢复 Rust + TS 混合项目（SpecCode 自身，多语言 AST，排除 node_modules/target）
SpecCode/target/debug/gen-arch-llm.exe "SpecCode" --roots "crates,apps/web/src" --excludes "node_modules,target,dist,.claude"
```

**产出**：
- architecture.yaml（含 `system.type`=架构类型、`recovery.mode: llm`、`recovery.ambiguities` 歧义列表）
- layout.yaml（画布渲染用，透传 architecture_type）

**输出日志会提示**：模块/组件/关系/规则数 + 架构类型 + 歧义清单（待架构师裁决）。

---

## 3. gen-rules-agent —— 生成规则上下文（⚠️ 已废弃）

**用途**：早期"教"的实现——把 architecture.yaml 翻译成 rules-agent.md 注入 agent 上下文。

```
用法: gen-rules-agent [--arch <architecture.yaml>] [--output <rules-agent.md>]
```

> ⚠️ **已废弃**：此命令把 architecture.yaml 翻译成 markdown，违反"YAML 单一真相源 + agent/人共同消费"设计（见《SpecCode 约束层设计与开发.md》§3.2.3 修正记录）。**改为 YAML 原切片检索（guard-query）**。代码保留供参考，不应用于新开发。

---

## 4. guard-query —— 规约检索内核（Task A）

**用途**：输入文件路径 → 输出所属模块 + 相关规则 + 相关豁免（**architecture.yaml 原 YAML 切片**）。写代码前自查、agent 注入的信号源。

```
用法: guard-query --file <文件路径> [--arch <architecture.yaml>]
```

| 参数 | 必填 | 说明 |
|---|---|---|
| `--file` | ✅ | 要查询的文件路径（相对/绝对均可）|
| `--arch` | ❌ | architecture.yaml 路径（默认 `test/UnibridgeBackend/.speccode/.architecture/architecture.yaml`）|

**示例**：
```bash
# 查 AuthService 归属（domain 模块 + 涉及规则）
SpecCode/target/debug/guard-query.exe --file "test/UnibridgeBackend/src/main/java/com/unibridge/backend/domain/auth/AuthService.java"

# 查未收录的新文件（LCP 回退到包前缀所属模块）
SpecCode/target/debug/guard-query.exe --file "test/UnibridgeBackend/src/main/java/com/unibridge/backend/domain/auth/NewFile.java"

# 查其他项目的规约
SpecCode/target/debug/guard-query.exe --file "src/foo/Foo.java" --arch "test/spring-petclinic-main/.speccode/.architecture/architecture.yaml"
```

**输出**（YAML 切片示例）：
```yaml
file: test/UnibridgeBackend/src/main/java/com/unibridge/backend/domain/auth/AuthService.java
module:
  id: m-2
  name: domain
  level: 1
  kind: layer
component:
  id: c-3
  name: auth
rules:
  - id: r-g-001
    type: DENY
    scope: GLOBAL
    from: m-3
    to: m-2
    description: m-3 不能依赖 m-2（反向分层）
  ...
```

**边界行为**：未知路径 → `module: null`（不崩溃）；未收录文件 → 最长公共前缀回退。

---

## 5. guard-validate —— 代码级增量检查（M2.5 内核）

**用途**：检查一个文件的依赖目标是否违反架构规则（GLOBAL DENY 反向分层）。写中拦截（PreToolUse hook 预检）和写后门禁的判定内核。**tree-sitter 五关系提取（import/extends/implements/字段类型/方法调用）已完成 + B2 diff 增量 + `--project` 项目级借道检测（BFS 传递闭包反绕过）**。

```
用法: guard-validate --file <文件路径> [--arch <architecture.yaml>] [--imports a,b,c]
      guard-validate --project <项目根> [--arch <architecture.yaml>]   # 全项目借道检测
```

| 参数 | 必填 | 说明 |
|---|---|---|
| `--file` | ✅ | 要检查的文件路径（相对/绝对均可；新文件不在源码树时用 package 声明兜底解析模块）|
| `--arch` | ❌ | architecture.yaml 路径（默认 `test/UnibridgeBackend/.speccode/.architecture/architecture.yaml`）|
| `--imports` | ❌ | 只校验指定 import（B2 diff 增量：hook 传新增 import，存量已知违规放行）|

**判定逻辑**（单文件模式）：
1. 读文件 → tree-sitter 提取**五关系**依赖目标（import + extends + implements + 字段类型 + 方法调用 receiver；注释/字符串天然排除；符号解析：全限定直接用 / simple 查 import 映射，未 import 的 simple 跳过）
2. 文件所属模块：优先按路径解析（复用 guard-query 检索内核），失败用 `package` 声明包前缀兜底
3. 每个依赖目标 → 目标模块 → 命中 GLOBAL DENY（文件模块→目标模块）→ 违规
4. 同模块依赖、目标未归属模块 → 跳过

**项目模式（--project）**：scan_lite 全项目依赖图 → 对每个 GLOBAL DENY (ma, mb)，BFS 传递闭包检查 ma 模块对象是否**间接**触达 mb → 检出「借道」链（A → X → C）。直接边由单文件检查拦，此处只报间接依赖绕过。

**示例**：
```bash
# 检查真实文件（Unibridge AuthService 检出真实违规：domain import application）
SpecCode/target/debug/guard-validate.exe --file "test/UnibridgeBackend/src/main/java/com/unibridge/backend/domain/auth/AuthService.java"
```
```yaml
file: .../domain/auth/AuthService.java
module: domain (m-2)
package: com.unibridge.backend.domain.auth
imports: 69
violations: 1
  - rule_id: r-g-002
    from: m-2
    to: m-1
    import: com.unibridge.backend.application.shared.RateLimitService
    message: m-2 不能依赖 m-1（反向分层）
=> 发现 1 条违规 import（将被护栏拦截）
```

**边界行为**：无 import 文件 → 通过；import 目标未归属模块 → 跳过（不误报）；未知模块文件 → 无法判定返回空。

---

## 6. gen-teach-index —— 生成「教」薄索引（M3 前）

**用途**：生成常驻上下文的薄索引（模块边界 + 约束摘要）+ 路由表 + CLAUDE.md 注入片段。完整规则按需走 guard-query（YAML 原切片）。

```
用法: gen-teach-index [--arch <architecture.yaml>] [--out <目录>]
```

**示例**：
```bash
SpecCode/target/debug/gen-teach-index.exe
# → rules-thin.yaml（模块表+约束）+ routes.yaml（意图→skill）+ CLAUDE.md @ 片段
```

## 7. semantic —— 语义信号处理（M3 MVP）

**用途**：摄取用户上传的 markdown（ADR/需求文档）→ ID+标题+描述索引；关键词检索。**embedding（向量）待开源模型接入**。

```
用法:
  semantic index --dir <文档目录> [--out <semantic.yaml>]   # 摄取
  semantic search --query <关键词> [--index <semantic.yaml>] # 检索
```

**示例**：
```bash
SpecCode/target/debug/semantic.exe index --dir "docs/specs" --out "docs/specs/semantic.yaml"
SpecCode/target/debug/semantic.exe search --query "登录" --index "docs/specs/semantic.yaml"
# → S-002 | TODO | ...（ID + 标题 + 命中描述）
```

## 8. hooks 与护栏（拦·写中 / 拦·写后）

| 构件 | 位置 | 作用 |
|---|---|---|
| **PreToolUse hook**（写中）| `test/UnibridgeBackend/.claude/hooks/specguard-hook.py` | 拦截 Edit/Write → guard-validate → 违规 deny（Exit 2 + reason）|
| **hook 注册** | `test/UnibridgeBackend/.claude/settings.json` | matcher `Edit|Write` → 调 hook |
| **pre-commit**（写后）| `test/UnibridgeBackend/.speccode/hooks/pre-commit.sh` | 暂存区 .java 变更 → guard-validate → New 违规阻塞提交 |

---

## 9. speccode init —— 约束层一步脚手架（对外超命令）

**用途**：把当前手动部署（生成薄索引 + skill/hook/settings.json/CLAUDE.md `@` + 安装 pre-commit）一步完成。脚手架模板由 `include_str!` 编译期嵌入（`crates/spec-server/templates/`），单 bin 自包含。

```
用法: speccode init [--project <dir>] [--mode greenfield|brownfield] [--bin-path <dir>] [--dry-run] [--force]
```

| 参数 | 必填 | 说明 |
|---|---|---|
| `--project <dir>` | ❌ | 目标项目根（默认当前目录）|
| `--mode` | ❌ | `greenfield` 新项目（无规约 → 生成占位 architecture.yaml + 装脚手架）/ `brownfield` 存量项目（无规约 → 报错提示先恢复；**默认**）|
| `--bin-path <dir>` | ❌ | guard-validate 所在目录（默认解析当前 exe 同目录 / PATH）|
| `--dry-run` | ❌ | 只打印计划动作，不执行 |
| `--force` | ❌ | 覆盖已存在脚手架文件（默认幂等跳过）|

**行为**：
- 有 architecture.yaml → 派生 rules-thin.yaml + routes.yaml（与 gen-teach-index 输出**逐字节一致**，零 LLM）
- 无规约 + greenfield → 写占位规约 + 装脚手架；无规约 + brownfield → 报错
- **不覆盖用户文件**：settings.json 合并（保留已有 hook entry）、CLAUDE.md 追加（幂等）、已存在的非 SpecCode `.git/hooks/pre-commit` 警告跳过
- 生成文件带 `SpecCode generated by speccode init` 标记；hook/pre-commit 里 guard-validate 路径**生成时写入**（保留 `SPECCODE_GUARD_VALIDATE` 环境变量覆盖）
- greenfield 期（无规约）guard-validate no-op 放行 → hook/pre-commit 不误拦

**示例**：
```bash
# 存量项目：一步装约束层
SpecCode/target/debug/speccode.exe init --project "myapp" --bin-path "SpecCode/target/debug"

# 新项目预览（不执行）
SpecCode/target/debug/speccode.exe init --project "newapp" --mode greenfield --dry-run
```

---

## 10. speccode eval —— 约束层护栏评测

**用途**：离线确定性评测护栏——预设违规/合规**剧本集**，驱动 guard-validate 判定链路（extract_deps + check_dependencies，与真实 hook/pre-commit 同一链路），量化**拦截率 / 泄露率 / 误拦率**。反哺护栏开发：泄露率/误拦率升 → 判定盲区或误报，优先修。

```
用法: speccode eval [--arch <architecture.yaml>] [--scenarios <yaml>] [--report <out.md>]
```

| 参数 | 说明 |
|---|---|
| `--arch` | architecture.yaml（缺省用内置 demo 架构：layered + r-g-002 domain→application DENY）|
| `--scenarios` | 外部剧本 YAML（缺省用内置剧本集：import/extends/implements/全限定名绕过 + 合规边界）|
| `--report` | 写 markdown 报告文件（缺省只打印 stdout）|

**剧本 YAML 格式**：
```yaml
scenarios:
  - id: unibridge-import-violation
    desc: "domain import application（真实违规形态）"
    file: "src/main/java/com/unibridge/backend/domain/auth/Bypass.java"
    content: |
      package com.unibridge.backend.domain.auth;
      import com.unibridge.backend.application.shared.RateLimitService;
    expect: violation   # 或 pass
```

**指标含义**：
- **拦截率** = 违规剧本中被判违规 / 违规总数（拦的效果）
- **泄露率** = 违规剧本中未被判违规 / 违规总数（**最危险**：写违规没拦住）
- **误拦率** = 合规剧本中被判违规 / 合规总数（误伤）

**示例**：
```bash
# 内置 demo 架构 + 内置剧本（开箱即用）
SpecCode/target/debug/speccode.exe eval

# 真实项目架构 + 自定义剧本
SpecCode/target/debug/speccode.exe eval --arch "test/UnibridgeBackend/.speccode/.architecture/architecture.yaml" --scenarios "my-scenarios.yaml" --report "report.md"
```

**范围**：本命令评测"拦"的确定性维度。真 Agent 维度（首次合规率/自纠率）需 agent 运行环境，见《SpecCode 约束层验证设计.md》§3。

---

## 11. speccode guard exempt —— M3 架构师豁免裁决

**用途**：约束层唯一出口——架构师对特定依赖对豁免（**判定前过滤**，豁免后该依赖根本不算违规，区别于 baseline：存量违规仍检测只展示为技术债）。豁免写入 `<arch 同目录>/exemptions.yaml`（独立文件，不动 architecture.yaml 规约本体）。**guard-validate / hook / pre-commit / eval 共用 `load_arch_with_exemptions` 加载，豁免自动生效**——hook 不再拦已豁免的依赖。

```
用法: speccode guard exempt --from <组件id> --to <组件id> --reason <理由> [--arch <path>] [--list] [--dry-run]
```

| 参数 | 说明 |
|---|---|
| `--from <id>` / `--to <id>` | 依赖对（组件 id 优先，模块 id 兜底）|
| `--reason` | 豁免理由（**必填**，可审查）|
| `--arch` | architecture.yaml（默认 test/UnibridgeBackend，同 guard-validate）|
| `--list` | 列出当前豁免 |
| `--dry-run` | 预览追加，不写入 |

**语义**：组件对优先、模块对兜底，与规则引擎（/api/check）豁免一致——架构师裁决一次，规约级与代码级同时生效。

**Agent 闭环（v1.12 + v1.13）**：hook deny 消息含**豁免引导**——v1.13 起解析违规的**组件对**（`from_component:`/`to_component:`），豁免命令用**组件级**（精确裁决，避免模块级一刀切放行整个模块对；模块级兜底）。Agent 被拦后若依赖合理，可 AskUserQuestion 把决定权交给开发者，开发者同意后运行 deny 消息里的豁免命令，豁免落地后重试 Write 即放行。hook 检查**项目自己的**规约+豁免（`--arch` 传入项目根 architecture.yaml）。Agent 理由不能自豁免——命令由架构师批准后执行。

**示例**：
```bash
# 列出豁免
SpecCode/target/debug/speccode.exe guard exempt --list --arch "test/UnibridgeBackend/.speccode/.architecture/architecture.yaml"

# 豁免 AuthService(c-3) 依赖 RateLimitService(c-1)
SpecCode/target/debug/speccode.exe guard exempt --from c-3 --to c-1 --reason "历史技术债，限期消化" --arch "test/UnibridgeBackend/.speccode/.architecture/architecture.yaml"
```

---

## 常见工作流

```
1. 恢复架构：gen-arch-llm（LLM）或 gen-arch（纯算法）→ architecture.yaml
2. 生成画布：spec-server 启动后 5186 画布渲染 layout.yaml
3. 规则校验：/api/check（服务层）
4. 检索自查：guard-query --file <文件>（写代码前确认归属/规则）
```

## speccode 命令树规划（对外 CLI 命名决策，2026-08-17）

**背景**：对外命令统一收敛到 **`speccode` 品牌超命令**。`specguard` 名弃用——npm registry 已占用（HTTP 200）+ 5 项目共享，含同行 [@yupanzi/specguard](https://www.npmjs.com/package/@yupanzi/specguard)（spec-guarded AI workflow，与我们约束层同构）、[通用 specguard](https://www.npmjs.com/package/specguard)（`npx specguard init` 一字不差）。已确定性验证 `speccode`/`spec-code` npm+crates 双空闲。内部 skill/hook 文件名保留 specguard（局部命名空间）。

**渐进收编映射**（当前 bin 保持可用，逐个收编为子命令，不一步重构）：

| 当前 bin | speccode 子命令 | 状态 |
|---|---|---|
| — | `speccode init` | ✅ 已实现（v1.7，2026-08-17）|
| — | `speccode eval` | ✅ 已实现（v1.9，2026-08-17）|
| `guard-query` | `speccode guard query` | ✅ 已收编（v1.10 转发）|
| `guard-validate` | `speccode guard validate` | ✅ 已收编（v1.10 转发）|
| — | `speccode guard exempt` | ✅ 已实现（v1.11 M3 豁免裁决）|
| `gen-teach-index` | `speccode teach index` | ✅ 已收编（v1.10 转发）|
| `semantic` | `speccode semantic index/search` | ✅ 已收编（v1.10 转发）|
| `gen-arch` / `gen-arch-llm` | `speccode arch [--llm]` | ✅ 已收编（v1.10 转发）|

> speccode 子命令**转发**到同目录现有 bin（参数透传、exit code 继承），现有 bin 保留兼容 hook/脚本。

**`speccode init` 范围**（参考 spec-kit specify init / OpenSpec openspec init）：生成薄索引（复用 gen-teach-index）+ 写 skill/hook/settings.json/CLAUDE.md @ + 安装 pre-commit，一步完成当前手动部署。参数 `--project <dir>` / `--mode greenfield|brownfield`。

## 待开发 CLI（规划）

- B3 完整版（calls/字段提取 + BFS 传递闭包反绕过）→ 归「扫描器统一优化」里程碑（tree-sitter）
- `arch-check`（M4 CLI 出口：规约校验 + 基线只读）
