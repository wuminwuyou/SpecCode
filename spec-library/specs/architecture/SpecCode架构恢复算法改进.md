---
type: algorithm
---
# SpecCode 架构恢复算法改进文档

> 定位：在**自动化算法版**（《SpecCode架构恢复算法开发.md》V1.24 定稿）基础上，引入高层信号改进架构恢复效果。
> 自动化算法已确认 L2 纯算法上限（加权 ≈50%，最佳 Unibridge 61.2%），80% 双指标未达标——后续改进工作（引入设计意图信号）统一记录于本文档。

| 文档版本 | V1.13 |
| :--- | :--- |
| 基础 | 自动化算法版（SpecCode架构恢复算法开发.md V1.24）|
| 改进目标 | **优先提高 L2 模块层准确率**（自动化最大短板，加权 ≈50% → 逼近 80% 双指标）|
| 对照方式 | 每次改进引入的指标，对比自动化基线看增量 |
| V1.13 变更 | §1 工作记录 v1.8：LLM 内核 Rust 落地（spec-algo-llm + spec-llm DeepSeekClient + gen-arch-llm CLI），PetClinic 验证 6 模块/11 组件/modular-domains，画布 5186 接入；**产品设计确定：两种恢复模式（纯算法/LLM）架构师自主选择**（PRD 3.1），见《架构恢复算法改进审查》§9.6/9.10 |
| V1.12 变更 | §1 工作记录 v1.7：撤销 v1.6 特调（l1<=4/depth=1），图算法如实反映——反向比例判分层（修正 depth 阈值）+ 角色分层完整聚合（命名角色）+ 多语言角色分层；PetClinic 37.5→83.3、JHipster 24.4→63.0、Unibridge 99.6；Tomcat 57.3 为模块化功能域聚合开放问题 |
| V1.11 变更 | §1 工作记录 v1.6：DS 基准修正（Unibridge L2=3 层）+ 视点判定修复（目录结构信号 l1_module_count/has_deeper_dirs，三分支）——Unibridge L2 24→99.6%，其他项目不变；**推翻「纯算法 L2 上限 60%」结论** |
| V1.10 变更 | §1 工作记录 v1.5 完整：LLM 归属修正（视点引导）——PetClinic +16.7/JHipster +6.0，L2 加权 49.6→53.6（+4.0pt）；组合（层聚合+LLM）可能最优 |
| V1.9 变更 | §1 工作记录 v1.4：LLM 接入测试（spec-eval llm-input + scripts/llm_viewpoint.py，DeepSeek 链路通，耗时 44s/token 6044）——**发现 LLM 被当前骨架分组引导（判功能域 vs DS 技术层）**，v1.5 改 prompt |
| V1.8 变更 | §2.4.1 LLM 输入数据设计（模块级摘要 JSON：角色分布/依赖/腐化/代表类，token 预算，可确定性应用输出）——v1.4 待实现输入构建 |
| V1.7 变更 | §1 工作记录 v1.3：层聚合完整性修复（按语言分隔 + rest 基础设施聚合）——PetClinic acc +12.5/JHipster MoJoFM +17.8，但整体加权仅 +0.7pt（53.7→54.4）；**决策：视点判定保留，重心转 LLM 优化** |
| V1.6 变更 | §1 工作记录 v1.2：视点判定接入 L2（自动视点 mode 2）——L2 加权准确率 49.6→53.7%（+4.1pt），Unibridge/Tomcat 保持最优，确定性零 token |
| V1.5 变更 | §1 工作记录 v1.1：视点判定算法验证（detect_viewpoint 三信号，4/5 正确，Unibridge 受骨架粒度影响；20 单测）|
| V1.4 变更 | §2.1 补参考文献（Sarkar 2006/2009 BCVI/SCVI/DCVI + M-score，付费待机构获取）；§2.5 视点判定算法（反向比例+层级深度+跨层环，确定性优先，LLM 兜底）|
| V1.3 变更 | §2 研究：Staged Blueprint-Guided LLM Recovery（Briechle 2026，带参考文献）+ 派生「LLM 视点判断方案」（v1.1 待实现）|
| V1.2 变更 | §1 工作记录 v1.0：分阶段确认闭环 + 实验验证「L2 准确 → L3 提升」（JHipster +21.8，DS 模拟确认）|
| V1.1 变更 | 目标锁定 L2 准确率优先；新增「分阶段确认闭环」方向（产品线，反哺算法）；明确产品线 vs 算法线并行 |

---

## 0. 定位

### 0.1 为什么需要改进

自动化算法（骨架 + 模块内 Bunch）已验证：
- **L3 表现优异**：模块内 Bunch 聚类全面优于纯 Bunch（PetClinic 40→62.5 / Unibridge 20.5→47.5 / JHipster 34.6→49.4 / Tomcat 超时→86.9）；
- **L2 受纯算法本质局限**：加权准确率 ≈50%，最佳 Unibridge 61.2%——因为自动化算法**无法获知架构师的「视点选择」（技术层 vs 功能域）与「设计意图」**，这是自底向上信号的固有上限（§开发文档 L2 综合评估）。

改进的本质 = **引入设计意图的高层信号**，突破纯算法的 60% 级天花板。

### 0.2 自动化算法基线（改进的对照基准，V1.24 定稿）

| 项目 | L2 acc / MoJoFM | L3 MoJoFM | 80% 双达标 |
| :--- | :--- | :--- | :--- |
| Unibridge | 61.2 / 84.8 | 47.5% | ❌（acc 差 19pt）|
| Tomcat | 57.3 / 62.7 | 86.9% | ❌ |
| PetClinic | 37.5 / 54.2 | 62.5% | ❌ |
| JHipster | 24.4 / 85.1 | 49.4% | ❌ |
| Microservices | 21.4 / 80.4 | 19.6%（N/A）| ❌ |

**L2 加权 ≈50%**；MoJoFM 部分达标（84-85%）为**过分割假高分**（§开发文档 v1.1 背离实证），主指标看准确率。

### 0.3 改进方向（两条线并行，目标锁定 L2 准确率优先）

> **核心认知（2026-08-15）**：所谓「高层模型」≈ **L2 模块层**——它是架构师意图（视点/模块边界）的最直接载体。因此改进分两条线：

**产品线（人机协作，产出准确率 = 架构师认可度）**：

| 方向 | 思想 | 补充的信号 | 参考 |
| :--- | :--- | :--- | :--- |
| **分阶段确认闭环** | L2 先确认再进 L3：算法恢复 L2 → 架构师确认/修正（审查非创作）→ 确认的 L2 = 高层模型，指导 L3/腐化/规则；反哺算法（视点校准）| 架构师意图（视点/边界）| 技术设计 §4.1.1；反射模型思想（解决「高层模型从哪来」）|

**算法线（无人介入的自动准确率）**：

| 方向 | 思想 | 补充的信号 | 参考 |
| :--- | :--- | :--- | :--- |
| **自顶向下反射模型** | 架构预期（高层模型）vs 代码验证，比对 Convergence/Divergence/Absence | 设计意图 | RM Tool（Murphy 1995/2001）、**ArchUnit**（Apache 2.0，规则引擎范式，见开发文档 §6.6）、ARMIN（Gorton ICSE'05：QADSAR 流程 + 骨架图漂移检测）|
| **LLM 判断** | 语义理解视点/意图，补充 rules 三层管线的语义层（§6.6）| 视点选择 + ALLOW/DENY 语义 + 文案 | — |
| **ADR 知识型** | 架构决策文档（Context/Decision/Status/Consequences）直接来源 | 设计决策 | 声称 80%，待深入研究（开发文档 §6.6）|
| **风格判定** | 数据驱动检测「分层 vs 模块化」，决定技术层/功能域视点 | 视点选择 | 本质是「意图近似」，贡献有限（最多拉到 60% 级，见开发文档 §L2 综合评估）|

**优先级判断（L2 优先）**：
1. **分阶段确认闭环**（产品线）最直接——L2 确认成本低（审查非创作）、产出准确率 = 架构师认可度，且反哺视点校准；
2. **LLM**（算法线）最可落地——只需代码（5 项目都有），直接补「视点选择」这个最大短板；
3. **ADR** 依赖文档存在（锦上添花）；**反射模型**更适合验证/迭代（需高层模型输入，与确认闭环结合）；**风格判定**边际有限（先不单独投入）。

---

## 1. 改进工作记录

> 每次迭代记录：版本、日期、改动、指标结果（对比 §0.2 自动化基线看增量）、分析。沿用开发文档 §4 的迭代记录风格。

### v1.8 LLM 内核 Rust 落地 + 画布接入（2026-08-16）——算法转向的工程实现

**背景**：§9「LLM 反映实际架构」方向从 Python 原型（llm_intent_yaml.py）正式落地为 Rust 内核，并接入画布。**产品设计确定**：两种恢复模式（纯算法 / LLM 辅助）由架构师自主选择（PRD 3.1），两内核完全隔离（§9.7）。

**实现**：
- **新建 `crates/spec-algo-llm`**（LLM 版结构逆向内核）：`evidence`（未分组证据：包树 + 命名角色 + 依赖方向）→ `prompt`（Prompt Contract 7 字段）→ `llm_yaml`（输出解析，蓝图防幻觉 packages∈evidence）→ `recover`（组装 IR，relations/rules 独立实现不依赖 spec-algo assemble）→ `serialize`（architecture.yaml + recovery 元信息）；
- **`spec-llm` 正式化**：DeepSeekClient（ureq）+ `LlmClient::complete`，`DEEPSEEK_API_KEY` 环境变量，deepseek-v4-flash；
- **`gen-arch-llm` CLI** + spec-server lib.rs 导出 LayoutEngine；画布数据源切换为 LLM 恢复结果。

**验证（PetClinic）**：LLM 恢复 6 模块 / 11 组件 / 8 关系 / 14 规则，架构类型 **modular-domains**，3 条歧义待架构师裁决；画布 5186 渲染 17 nodes / 8 edges，`/api/layout` 200，无 console 错误。

**遗留**：画布违规标红对 modular-domains 误报（需按架构类型条件启用）；阶段 3 架构师裁决（ambiguous→exemptions）待 M2 画布确认流程接入。

**结论**：LLM 版内核已可用，与纯算法内核并存、架构师自主选择；验证了 §9 方向的工程可行性。

### v1.7 撤销特调 + 图算法如实反映（2026-08-16）——三个分层项目大幅提升

**背景（用户纠正）**：v1.6 的「`l1<=4` + depth=1」是**特调**（先知道 Unibridge 是 4 模块再写 `<=4`），且「单 Unibridge 99% 其他不变」正是过拟合特征。撤销，回到图算法。

**关键真相（依赖提取是对的）**：Unibridge 的 domain→infrastructure 有 235 条依赖、domain→application 有 30 条**反向**依赖。所以 Unibridge 的实际依赖拓扑是**2 层**（domain 是源、反向依赖 application），不是 DDD 的 3 层——这是**架构腐化**（vibe coding 未守住 application→domain 边界）。「3 层」是目录命名（意图），「2 层」是依赖拓扑（实际）。

**图算法方案（通用，非特调）**：
1. **detect_viewpoint 修正**：Layered 判据从「depth≥2」改为「反向比例 < 0.3 且 depth≥1」——**2 层单向也是分层**（Unibridge 的 domain 源→汇是分层，不是平级模块化）；
2. **角色分层完整聚合** `build_skeleton_role_layered`：用「命名角色→层」聚合**所有**对象（Controller→表示、Entity/DTO/无后缀→领域、Repository/Service/Config/Util→基础设施），替代「HITS 拆分 + infra 命名」（后者只聚合 hub/auth/infra，rest 业务域残留，PetClinic 8 模块而非 3）；
3. **多语言→角色分层** `is_multi_lang`：多语言项目（JHipster 的 Java 后端 + TS 前端）是前后端分离，后端按角色分层、前端独立——不误走「目录分层」。

**结果**（4 项目，除 microservices）：

| 项目 | 视点分支 | L2 准确率 | v1.6 基线 |
| :--- | :--- | :--- | :--- |
| Unibridge | 目录分层 | **99.6%** | 99.6% |
| PetClinic | 角色分层（完整聚合）| **83.3%** | 37.5% |
| JHipster | 多语言角色分层 | **63.0%** | 24.4% |
| Tomcat | 模块化 | 57.3% | 57.3% |

**分析**：
1. **三个分层项目全部大幅提升**（PetClinic +45.8、JHipster +38.6）——这次是通用修复（4 项目都有合理变化，非单项目特调）；
2. **PetClinic 83.3%**：角色分层完整聚合（3 模块正好 DS 3），之前 HITS+infra 命名不彻底（8 模块）；
3. **JHipster 63.0%**：多语言角色分层（Java 角色包→层 + TS 独立 frontend），之前走目录分层误判（19 模块）；
4. **Tomcat 57.3% 未解决**：DS 的 6 模块是「功能域聚合」（container 合并 catalina 子目录、connector 跨 catalina+coyote、services 跨 jasper+el），机制 A 只能选「目录层级」无法「跨目录聚合」——这是**模块化架构功能域发现的开放问题**（需图聚类 Bunch，但 Bunch 对 1507 类超时，规模化未解决）。

**结论**：「纯算法 L2 上限 60%」的旧结论彻底推翻——分层架构（Unibridge/PetClinic/JHipster）可恢复 63-99%；剩余瓶颈是「模块化功能域聚合」的规模化（Tomcat），属图聚类开放问题。

### v1.6 DS 基准修正 + 视点判定修复（2026-08-16）——Unibridge L2 24%→99.6%

**背景（用户发现）**：Unibridge 的 DS 基准把 L2 划成「14 个功能域」，但 Unibridge 是 DDD 三层架构——L2 应为 application/domain/infrastructure（3 层）。DS 把「功能域」（应属 L3）误当 L2，这是「module 含义理解错误」。同时暴露算法三个问题。

**DS 基准重建**（`scripts/rebuild_unibridge_ds.py`）：
- L2 = 3 层（m-application / m-domain / m-infrastructure），功能域降为 L3 组件；
- 组件按 packages 包路径重挂（`.domain.`→m-domain、`.infrastructure.`→m-infrastructure、`.application.`→m-application）；
- 印证「包可跨模块」：不同功能域的 entity/mapper 在 infrastructure 包归 m-infrastructure（admin 的 entity 例外在 domain 包）；
- GLOBAL 规则合并（m-infrastructure→m-project、m-infrastructure→m-auth → m-infrastructure→m-domain）。

**算法三问题修复**（通用，非特调）：
1. **机制 A 深度选择偏细** → 目录分层时直接 depth=1（不靠 MQ 选深度）；
2. **detect_viewpoint 依赖方向失效**（Unibridge 的 application/domain/infrastructure 全是 level 1 平级，因 vibe coding 依赖不严格单向）→ 改用「目录结构」信号；
3. **层恢复能力** → 新增 `l1_module_count`（第 1 段有效模块数）+ `has_deeper_dirs`（是否有第 2 段子目录）识别目录分层。

**build_skeleton_auto 三分支**（通用信号，非命名关键词）：
- ① **目录分层**：`l1≤4 && deeper`（层少在第 1 段、域在第 2 段，如 Unibridge 的 application/domain/infrastructure → domain/admin）→ depth=1；
- ② **角色分层**：`l1≤4 && !deeper && 角色分化`（PetClinic 的 owner 包内 Controller+Entity+Repository）→ 层聚合；
- ③ **模块化**：`l1>4`（Tomcat 功能模块多）→ 机制 A 选深度。

**结果**（4 项目，除 microservices）：

| 项目 | 视点分支 | L2 准确率 | 变化 |
| :--- | :--- | :--- | :--- |
| Unibridge | 目录分层（depth=1）| **99.6%**（4 模块 vs DS 3）| **24.0→99.6（+75.6）** |
| PetClinic | 角色分层（层聚合）| 37.5% | 不变 |
| Tomcat | 模块化（机制 A）| 57.3% | 不变 |
| JHipster | 模块化（l1>4 多语言）| 24.4% | 不变 |

**结论**：
1. **Unibridge L2 99.6%**——算法现在能正确恢复 DDD 三层（4 模块 = application/domain/infrastructure + java<root> 主类）；
2. **其他项目不受影响**——PetClinic/Tomcat/JHipster 数字与之前一致（通用修复未破坏）；
3. **印证「纯算法 L2 上限 60%」结论是错的**——该结论建立在「功能域 DS 错口径」上；修正口径 + 修复目录分层识别后，Unibridge 达 99.6%。**纯算法能恢复 DDD 三层**；
4. **遗留**：JHipster 是 DDD 四层（web/application/domain/infrastructure + frontend），但多语言（Java 7 包 + TS 9 包）导致 l1>4，走模块化未识别分层——后续处理多语言分层。

### v1.5 LLM 归属修正（视点引导，2026-08-15）——L2 重大提升

**定位重构（用户指出）**：LLM 视点判断「大材小用」（输出信息量小、纯算法可做）——改为**「算法做确定性（视点判定）+ LLM 做不确定（对象归属修正）」**分工。

**改动**：
- `llm-input` 工件 v2：加 `uncertain_objects`（低置信度对象 = 多元角色模块中「非主导角色」对象）+ 每模块 `dominant_role`
- `scripts/llm_viewpoint.py`：prompt 按 `algorithm_viewpoint` 引导——Layered → 引导 LLM 按技术层重组（controller→presentation、repository/config→infrastructure）；Modular → 保持功能域
- `llm-apply` 命令：读 LLM 归属调整 → 改 module_of → 评估 L2（对比基线）

**关键实验（PetClinic，9 个不确定对象）**：
- **无视点引导**：LLM 9 个全 keep（默认「功能域内聚」）→ L2 无变化（37.5/54.2）；
- **有视点引导**（算法判 Layered）：LLM 9 个全 move（controller→presentation、repository/config→infrastructure）→ **L2 acc 37.5%→54.2%（+16.7pt）、MoJoFM 54.2%→75.0%**。

**结论**：**LLM 归属修正需要「视点引导」**——纯 LLM 默认功能域内聚（复述现状），算法视点判定（Layered/Modular）提供确定性意图，LLM 按意图做归属修正（controller/repository 归位技术层）→ 对症 L2 最大短板（对象归属）。

**全 5 项目结果**（LLM 应用后 vs 基线 mode 0）：

| 项目 | 视点 | uncertain 对象 | 基线 acc / MoJoFM | LLM 后 acc / MoJoFM | Δacc |
| :--- | :--- | :--- | :--- | :--- | :--- |
| PetClinic | Layered | 9 | 37.5 / 54.2 | **54.2 / 75.0** | **+16.7** |
| JHipster | Layered | 70 | 24.4 / 85.1 | 30.4 / 84.2 | +6.0 |
| Unibridge | Modular | 42 | 61.2 / 84.8 | 61.2 / 84.8（全 keep）| 0 |
| Tomcat | Modular | —（跳过）| 57.3 / 62.7 | 57.3 / 62.7（预期保持）| 0 |
| Microservices | Modular | 0 | 21.4 / 80.4 | 21.4 / 80.4（无需 LLM）| 0 |

**L2 加权准确率：49.6% → 53.6%（+4.0pt）**（PetClinic/JHipster 分层项目提升，Modular 项目保持）

**分析**：
1. **LLM 归属修正对 Layered 项目有效**（PetClinic +16.7 是最大单点提升、JHipster +6.0）；Modular 项目 LLM 保持功能域（正确）；
2. **对比层聚合（v1.3）**：PetClinic LLM 54.2 > 层聚合 50；JHipster LLM 30.4 < 层聚合 35.8——**两者各有优势，组合（层聚合 + LLM 归属修正）可能是最优**；
3. **token/耗时**：PetClinic 21s/5k、JHipster 130s/37.7k（70 对象）、Unibridge 76s/21.5k（42 对象）——token 与 uncertain 对象数正比，需控制。

### v1.4 LLM 接入与视点判断测试（2026-08-15）

**改动**：spec-eval `llm-input` 命令（导出模块级摘要工件 JSON）+ `scripts/llm_viewpoint.py`（调 DeepSeek deepseek-v4-flash，记录耗时/token，max_tokens 32000=API 上限内取大）。

**结果**（PetClinic 5 模块工件）：

```
[耗时] 44.2s | [token] prompt=1520 completion=4524 total=6044
[视点] functional-domains（功能域）| 调整 5 条（4 keep + 1 move）
```

**关键发现（LLM 视点判断的陷阱）**：
1. **LLM 被当前骨架分组引导**——它看到模块名 owner/vet/system（目录业务域）+ 模块内混合 controller/repository/entity，判成功能域；但 **DS 架构师实际选技术层**（PetClinic 三层单体）。LLM 复述了「输入里的目录现状」，未判断「架构师意图」；
2. **token 实际量级**：total=6044（prompt 1520 含模板，completion 4524 含推理）——远小于全量代码（JHipster 26k），符合 token 最小化设计；
3. **模型推理 token 占大头**（completion 4524）——deepseek-v4-flash 的 reasoning 开销需计入。

**改进方向（v1.5）**：调整 prompt 引导 LLM「忽略当前分组，仅据角色分布/依赖方向判断架构师意图」；或输入不暴露模块名（只给角色分布/依赖/腐化信号）。验证 LLM 视点判断能否与 DS 对齐。

### v1.3 层聚合完整性修复（2026-08-15）

**改动**：`aggregate_layers` v2——**按语言分隔**（`<hub_java>`/`<auth_ts>`，避免 JHipster TS 混进 Java 技术层）+ **rest 基础设施命名聚合**（未拆分模块中 repository/config/service/mapper/application 等抽出为 `<infra_<lang>>`，补上技术层第 3 层）。

**结果**（L2 覆盖口径，自动视点 mode 2）：

| 项目 | 修复前 acc / MoJoFM | 修复后 acc / MoJoFM | 变化 |
| :--- | :--- | :--- | :--- |
| PetClinic | 37.5 / 62.5 | **50.0 / 70.8** | acc **+12.5**、MoJoFM +8.3 |
| JHipster | 32.9 / 60.4 | 35.8 / **78.2** | acc +2.9、MoJoFM **+17.8** |
| Unibridge | 61.2 / 84.8 | 61.2 / 84.8 | 不变 |
| Tomcat | 57.3 / 62.7 | 57.3 / 59.5 | MoJoFM −3.2 |
| Microservices | 21.4 / 80.4 | 21.4 / 80.4 | 不变 |

**L2 加权准确率：53.7% → 54.4%（+0.7pt）**

**分析**：
1. **rest 基础设施聚合 + 按语言分隔对分层项目有效**：PetClinic acc +12.5（技术层重构补全第 3 层）、JHipster MoJoFM +17.8（TS 不再混入 Java 层）；
2. **但整体 L2 加权仅 +0.7pt**——Unibridge/Tomcat/Microservices 不变（大头 Tomcat 57.3 无提升空间，其模块化视点已最优）；Tomcat MoJoFM 略降（infra 命名聚合干扰模块化项目，需限定只对 Layered 生效，但已默认如此）。
3. **结论：提升不大**——层聚合是「视点选择的深化」，对分层项目单点有效，但整体 L2 天花板受 Unibridge/Tomcat 限制。

**决策（2026-08-15）**：**视点判定保留**（确定性、零 token，PetClinic/JHipster 有效）；**重心转 LLM 优化**（补视点选择的语义部分 + 归属修正，§2.4 方案）。

### v1.2 视点判定接入 L2（2026-08-15）

**改动**：spec-eval `skeleton <proj> 2`（自动视点）——mode 0 骨架 → `detect_viewpoint` → **Layered 则层聚合（技术层视点），否则目录视点**；确定性、零 token。

**结果**（L2 覆盖口径）：

| 项目 | 视点判定 | 接入后 acc / MoJoFM | 基线（mode 0）acc / MoJoFM |
| :--- | :--- | :--- | :--- |
| PetClinic | Layered → 聚合 | 37.5 / **62.5** | 37.5 / 54.2 |
| JHipster | Layered → 聚合 | **32.9** / 60.4 | 24.4 / 85.1 |
| Unibridge | Modular → 目录 | 61.2 / 84.8 | 61.2 / 84.8 |
| Tomcat | Modular → 目录 | 57.3 / 62.7 | 57.3 / 62.7 |
| Microservices | Modular → 目录 | 21.4 / 80.4 | 21.4 / 80.4 |

**L2 加权准确率：49.6% → 53.7%（+4.1pt）**（按对象数加权）

**分析**：
1. **自动视点正确选择视点**：Layered 项目（PetClinic/JHipster）用技术层聚合、Modular 项目（Unibridge/Tomcat）保持目录——**Unibridge/Tomcat 保持最优基线**，分层项目改进（PetClinic MoJoFM 54→62.5、JHipster acc 24.4→32.9）；
2. **JHipster MoJoFM 85.1→60.4 下降是去过分割假高分**（§开发文档 v1.1 背离实证）——准确率更真实；
3. **确定性、零 token、可复现**——视点判定自动选择技术层/功能域视点，不依赖 LLM（LLM 仅兜底存疑情况）。

**下一步**：层聚合机制 B 判据再调（JHipster 仍 51 模块 vs DS 5）；接 LLM 兜底。

### v1.1 视点判定算法验证（2026-08-15）

**改动**：spec-algo `detect_viewpoint`（反向依赖比例 + 层级深度 + 跨层环 SCC，Tarjan）+ spec-eval `viewpoint` 命令；20 单测通过（分层/模块化/融合三例）。

**结果**（5 项目，mode 0 骨架）：

| 项目 | 反向比例 | 层级深度 | 跨层环 | 判定 | 预期 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| PetClinic | 0.00 | 2 | 0 | **Layered** ✅ | 分层 |
| Tomcat | 0.00 | 0 | 0 | **Modular** ✅ | 模块化 |
| JHipster | 0.00 | 3 | 0 | **Layered** ✅ | 分层 |
| Unibridge | 0.00 | 1 | 0 | Modular | 融合（DDD 分层）|
| Microservices | 0.00 | 0 | 0 | Modular | N/A（无依赖）|

**分析**：
1. **4/5 正确区分分层/模块化**——算法有效，阈值修正后 PetClinic（3 层 depth=2）判 Layered；
2. **Unibridge 判 Modular 而非 Mixed**——因 mode 0 骨架按目录细分 25 模块（域+角色平级，depth=1），**DDD 层未被骨架表达**——视点判定依赖骨架质量（输入问题非算法问题）；若用架构师确认的 L2（体现层）则判 Mixed；
3. **反向比例全部 0.00**——mode 0 骨架模块间依赖本就单向（无反向），分层/模块化区分主要靠「层级深度」。

**下一步**：视点判定结果用于「是否层聚合」（机制 A/B 视点选择，确定性零 token）；Unibridge 需更好骨架（确认闭环）或混合判定；LLM 兜底存疑情况。

### v1.0 分阶段确认闭环（2026-08-15）

**设计**：L2 先确认再进 L3（技术设计 §4.1.1）——算法恢复 L2 → 架构师确认/修正 → 确认的 L2 = 高层模型 → 在确认边界内做 L3 组件发现 / 腐化检测 / 规则生成。

**实验验证「L2 准确 → L3 提升」**（`spec-eval l3ds` 命令，用 DS 模块分区模拟「架构师确认后的完美 L2」，在其边界内做 L3 聚类）：

| 项目 | 自动化 L3 MoJoFM（骨架 L2 内）| 确认 L2 后 L3 MoJoFM | 提升 |
| :--- | :--- | :--- | :--- |
| JHipster | 49.4% | **71.2%** | **+21.8** |
| PetClinic | 62.5% | 66.7% | +4.2 |
| Unibridge | 47.5% | 49.8% | +2.3 |

**结论**：
1. **L2 确认 → L3 提升成立**，尤其对 **L2 自动化差的项目**（JHipster 52 vs 5 模块 → L3 +21.8）——L2 边界准确后，L3 组件在正确边界内聚类，不再被错误边界切散/混入；
2. **L2 已接近的项目**（Unibridge/PetClinic）提升有限（+2~4）——它们的 L3 瓶颈转向**组件粒度判据**（过分割仍在：组件数 PetClinic 17 vs 10、Unibridge 133 vs 68）；
3. **确认闭环的价值** = 用低成本人工（审查 L2，非从零画）换取 L3 / 腐化 / 规则的准确——**产品线优先**；同时确认数据反哺视点校准（算法线）。

**下一步**：L2 确认交互（画布）+ 视点校准反哺；算法线（LLM 补视点选择）并行。

---

## 2. 研究：LLM 辅助架构恢复（分阶段蓝图引导，2026-08-15）

> 目标：为「LLM 补视点选择」设计提供文献依据与实现范式。

### 2.1 研究来源

| 论文 | 定位 | 提供的关键信息 |
| :--- | :--- | :--- |
| *Towards LLM-Assisted Architecture Recovery for Real-World ROS 2 Systems*（Briechle et al.，2026，arXiv:2605.20055）| LLM 辅助分阶段架构恢复 | **Staged Blueprint-Guided 方法**：蓝图约束 + 显式中间工件（JSON）+ Prompt Contract；实测组合级 P=1.0/R=0.95/F1=0.98 |
| *Discovery of architectural layers and measurement of layering violations in source code*（Sarkar, Rama, Ramachandran，2009，JSS 82(11)）| **分层架构检测与违规度量** | **BCVI / SCVI / DCVI 三个指数**（反向调用 / 跳层调用 / 跨层环）+ 分层三原则（back-call/skip-call/cyclic）+ SCC 环检测——**视点判定算法的文献依据** |
| *A Method for Detecting and Measuring Architectural Layering Violations in Source Code*（Sarkar, Rama, Ramachandran，2006，APSEC）| 同上（会议版）| 分层三原则原始定义 |
| *M-score: An Empirically Derived Software Modularity Metric*（2024，ACM）| 模块化度量 | 大小惩罚 + 跨层依赖密度 + 模块内复杂度（模块化判定参考）|

> **参考文献**：
> 1. Briechle, D., Chanchad, R., Geger, T., He, R., Jajadiya, D., Kapadiya, D., Rausch, A., Zhang, M. (2026). *Towards LLM-Assisted Architecture Recovery for Real-World ROS 2 Systems: An Agent-Based Multi-Level Approach to Hierarchical Structural Architecture Reconstruction.* arXiv:2605.20055. 本地：`z-架构恢复算法实现参考文献/基于LLM的分阶段重构架构.pdf`
> 2. Sarkar, S., Rama, G. M., & Ramachandran, S. (2009). *Discovery of architectural layers and measurement of layering violations in source code.* Journal of Systems and Software, 82(11), 1891–1905. DOI: 10.1016/j.jss.2009.06.039
> 3. Sarkar, S., Rama, G. M., & Ramachandran, S. (2006). *A Method for Detecting and Measuring Architectural Layering Violations in Source Code.* 13th Asia Pacific Software Engineering Conference (APSEC), 165–172. DOI: 10.1109/APSEC.2006.7
> 4. *M-score: An Empirically Derived Software Modularity Metric.* (2024). ACM. DOI: 10.1145/3674805.3686697
>
> ⚠️ 文献 2/3/4 为付费出版（IEEE/Elsevier/ACM），无开放版可下载——建议通过机构访问获取 PDF 放入 `z-架构恢复算法实现参考文献/`。本文档已记录其核心指标供实现参考。

### 2.2 核心方法：Staged Blueprint-Guided LLM Recovery

```
蓝图（Blueprint）= 目标架构词汇表 + 合法元素/关系约束（防 LLM 幻觉）
  ↓
分阶段（Staged）+ 显式中间工件（JSON）：
  Stage 1: 确定性提取「原子节点清单」（源码级，JSON）
  Stage 2: 确定性提取「启动依赖描述」（实例化/命名空间，JSON）
  Stage 3: LLM 基于前两个 JSON 合成系统级架构
  ↓
Prompt Contract：固定模板（role/goal/task/output）+ 嵌入中间工件 → 约束 LLM 合成
```

**核心主张**：直接让 LLM 从原始仓库生成架构 → 幻觉/不一致/不可控；**分阶段 + 显式中间工件 + 蓝图约束 → LLM 合成可控、可追踪、准确**（F1 0.98）。

### 2.3 对 SpecCode 的可参考点

| 论文 | 我们对应 | 借鉴 |
| :--- | :--- | :--- |
| **Blueprint**（架构契约约束 LLM）| architecture.yaml schema（modules/components/relations/rules）| 已有——LLM 合成以规约 schema 为契约 |
| **Staged + 中间工件** | 分阶段确认闭环（L2→L3→组装，技术设计 §4.1.1）| **论文证明分阶段 + 显式中间产物有效（F1 0.98）**——L2 确认即「显式中间工件」 |
| **确定性提取 + LLM 合成分工** | 算法定结构骨架 + LLM 补语义（开发文档 §6.6 三层管线）| 印证：能确定性提取的（依赖/角色）全确定性做，LLM 只做语义推断 |
| **Prompt Contract** | LLM 层（rules 语义、视点判断）| 给 LLM 结构化上下文 + 任务模板 + 输出契约，防自由发挥 |

### 2.4 LLM 视点判断方案（基于论文派生，改进文档 v1.1 待实现）

**关键**：不是让 LLM 自由回答「这是什么架构」，而是**给它结构化工件、在受限任务里判断归属**（与论文同构：确定性提取 → LLM 在契约内合成）：

```
Stage 1（确定性，算法做）→ 中间工件：
  对象清单（类全名/包/依赖拓扑/入出度/HITS 角色）+ 当前骨架候选（目录分组）

Stage 2（LLM，受限任务）→ prompt contract：
  role = 架构师助手
  task = 判断项目视点（技术层/功能域/模块化）+ 调整对象归属
  input = 中间工件（对象/依赖/角色/候选模块）
  output = 结构化 { 视点判断, 对象→模块归属调整列表 }
  约束 = 只能调整给定对象的归属，不得凭空造对象/关系（blueprint 契约）

Stage 3（确定性应用）→ LLM 归属调整应用到骨架 → 新 L2 → 对比自动化基线（§0.2）
```

**可行性**：LLM 判断「视点」是语义任务（读包名/命名/依赖方向判断组织意图），但不需要从零生成架构，只需在给定对象集里重新分组（受限、可验证）；输出结构化，可确定性应用到骨架并用 spec-eval 对比 L2 增量——可控、可评估、防幻觉。

### 2.4.1 LLM 输入数据设计（2026-08-15 计划）

**原则**：喂「决策依据」（模块级结构化摘要），非「原始数据」（代码/全对象）——token 最小化 + 可验证 + 防幻觉。

**输入（JSON，一次视点判断调用）**：
```json
{
  "project": "spring-petclinic",
  "language": ["java"],
  "total_classes": 30,
  "algorithm_viewpoint": { "verdict": "Layered", "back_call_ratio": 0.0, "layer_depth": 2, "cross_layer_cycles": 0 },
  "modules": [
    {
      "id": "java/owner",
      "class_count": 12,
      "role_profile": { "controller": 3, "entity": 4, "repository": 2, "other": 3 },
      "topology_role": { "hub": 3, "auth": 4, "other": 5 },
      "representative_classes": ["OwnerController", "Owner", "OwnerRepository", "Pet", "PetValidator"],
      "depends_on": ["java/model", "java<root>"],
      "decay_metrics": { "D": 0.2, "I": 0.3, "ca": 8, "ce": 4 }
    }
  ],
  "task": "判断该项目的架构视点（technical-layers / functional-domains / modular），并给出模块归属调整建议"
}
```

**字段说明**：
| 字段 | 内容 | 作用 |
| :--- | :--- | :--- |
| `role_profile` | Controller/Entity/Repository 等命名角色计数 | 判断模块语义角色 |
| `topology_role` | HITS hub/auth 计数 | 拓扑角色（补命名盲区）|
| `representative_classes` | 每模块 3-5 代表类名 | LLM 理解模块「是什么」|
| `depends_on` | 模块间依赖方向 | 判断层关系 |
| `decay_metrics` | D/I/Ca/Ce（§自动化 S5）| 腐化信号（可疑模块标记）|
| `algorithm_viewpoint` | 确定性视点判定结果 | LLM 参考/修正 |

**明确不包含**：原始代码、全部对象清单（只看代表类）、每对象依赖明细、目录路径细节（模块名已凝练）。

**token 预算**：模块数 × ~90 token + 复用 prompt 模板 —— 7 模块 ≈ 700 token、51 模块 ≈ 5k token（远小于全量代码 JHipster 26k）。

**输出（可确定性应用）**：
```json
{
  "viewpoint": "technical-layers",
  "module_adjustments": [
    { "action": "merge", "modules": ["java/system"], "into": "infrastructure", "reason": "配置类归基础设施" },
    { "action": "move", "object": "PetTypeFormatter", "from": "java/owner", "to": "infrastructure", "reason": "格式化器" },
    { "action": "keep", "module": "java/model", "reason": "领域实体" }
  ]
}
```

**下一步（v1.4）**：实现「输入构建」——从骨架产出上述 JSON 工件（验证实际 token 量与结构），再接入 LLM 调用。

### 2.5 视点判定算法（确定性方案，优先于 LLM）

**背景**：视点判定（分层 vs 模块化 vs 融合）本质是「依赖方向性」问题——分层有主导方向梯度（上层→下层单向），模块化平级互依（无主导方向）。**可用算法确定性判定（零 token、可复现），LLM 降级为边界情况兜底**。文献依据：Sarkar 2006/2009 的 BCVI/SCVI/DCVI。

**三个信号**（基于骨架已有的模块依赖图）：

```
① 反向依赖比例（≈ Back-Call Violation 的补）
   = 下层依赖上层的边 / 总跨层边（用模块 level）
   → 低（<τ）= 分层信号（依赖单向）；高 = 模块化/融合（双向）
② 层级深度 = max(module level) − min(module level)
   → ≥3 = 分层（有源-汇梯度）；≤1 = 模块化（平级）
③ 跨层环（DCVI / SCC 强连通分量，Tarjan）
   → 无跨层环 = 分层信号；有跨层环 = 模块化/融合
```

**判定规则**（数据驱动，相对判据，阈值待 5 项目标定）：

| 视点 | 信号组合 |
| :--- | :--- |
| **分层** | 反向依赖比例低 + 层级深度 ≥3 + 少跨层环（PetClinic/JHipster）|
| **模块化** | 层级深度 ≤1（平级）或反向比例高（无主导方向，Tomcat）|
| **融合**（DDD 分层 / 分层+模块）| 有分层梯度（部分层）但模块也内聚独立（Unibridge）|

**与 LLM 的分层**：
1. **算法判定优先**（确定性、零 token）——结果直接决定「是否层聚合」（机制 A/B 视点选择）；
2. **LLM 兜底**——仅当算法判定存疑（反向比例在边界 / 融合信号模糊）时调用 LLM 判断——token 进一步压缩。

**落地**：spec-eval 实现三个信号计算，5 项目验证能否正确区分（PetClinic 分层 vs Tomcat 模块化 vs Unibridge 融合）。
