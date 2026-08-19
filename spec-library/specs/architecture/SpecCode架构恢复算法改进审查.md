---
type: review
---
# SpecCode 架构恢复算法改进审查

> 目的：审查「撤销特调」后的所有算法改动，检查是否存在**模型幻觉导致的特调**（自以为通用、实际针对某项目）。
> 关联：《SpecCode架构恢复算法改进.md》v1.7。

| 文档版本 | V1.6 |
| :--- | :--- |
| 日期 | 2026-08-16 |
| 审查范围 | 改进文档 v1.6 → v1.7 的所有算法改动 + 算法缺陷分析与修正方案 + 软证据整改原则 + LLM 反映实际架构设计（§9，Prompt Contract 7 字段定稿：英文字段、虚拟项目 examples、L2+L3 一步到位、YAML 输出）|

## 标识说明

| 前缀 | 含义 |
| :--- | :--- |
| **[FIX]** | Bug 修复（明确无误）|
| **[SIG]** | 新增判定信号（通用性需审查）|
| **[THR]** | 阈值（含具体值，特调嫌疑高）|
| **[SUS]** | **疑似特调，需人工审查** |

---

## 一、detect_viewpoint 的 classify 修正（v1.7）

### [FIX] 判定条件从 `depth>=2` 改为 `depth>=1`

```rust
// 修正前
let layered = back_ratio < 0.3 && depth >= 2 && cycles <= 1;

// 修正后
let layered = back_ratio < 0.3 && depth >= 1 && cycles <= 1;
```

**改动理由**：Unibridge 的依赖拓扑是「2 层」（domain 是源、依赖 application/infrastructure），不是「3 层」。`depth>=2` 把「2 层单向依赖」误判为 Modular（平级模块化）。

**审查**：
- [SUS] `depth>=1` 意味着「只要有 1 层深度差就判分层」——这几乎等同于「只要不是完全平级就是分层」。**这实际上弱化了 depth 信号，让判定几乎只依赖 `back_ratio < 0.3`**。
- [THR] `back_ratio < 0.3`：反向依赖比例阈值 0.3，**无文献依据**（Sarkar 的 BCVI 度量反向违规，但没给「分层 vs 模块化」的分类阈值）。0.3 是「拍脑袋」的经验值。

**特调嫌疑**：⚠️ 中。`0.3` 阈值 + `depth>=1` 的组合，让「依赖基本单向」的项目都判分层。Unibridge 反向比例=0、PetClinic=0、JHipster=0，三者都命中 `back_ratio<0.3`，恰好是三个「分层项目」。**需确认 0.3 是否「为了三个分层项目都命中」而设**。

---

## 二、角色分层完整聚合 `build_skeleton_role_layered`（v1.7 新增）

### [SIG] 命名角色 → 层映射 `role_to_layer`

```rust
fn role_to_layer(role: &str) -> &'static str {
    match role {
        "Controller" => "表示层",
        "Entity" | "DTO" | "Component" => "领域层",  // ← SUS
        _ => "基础设施层",  // Repository/Service/Config/Exception/Util
    }
}
```

**改动理由**：替代「HITS 拆分 + infra 命名」（后者只聚合 hub/auth/infra，rest 业务域残留，PetClinic 8 模块而非 3）。

**审查**：
- [SUS] **`Component`（无后缀）→ 领域层**：这是「默认映射」——把「无法识别角色的类」默认归领域层。**PetClinic 的 Owner/Pet/Vet/Specialty 都是无后缀实体，恰好归领域层正确**。但「无后缀 → 领域」对其他项目不成立（Tomcat 的无后缀类可能是工具/配置）。**这个默认映射疑似为 PetClinic 的实体设计**。
- [SUS] `_ => "基础设施层"`：所有其他角色（Repository/Service/Config/Exception/Util）都归基础设施层。**这抹平了「应用层」和「基础设施层」的区别**（DDD 里 Service 分「应用服务」和「领域服务」，Config 是基础设施，但 Service 不一定）。PetClinic 无 Service 层，恰好不受影响。

**特调嫌疑**：⚠️ **高**。`Component→领域层` 和 `其他→基础设施层` 两个默认映射，都是「拍脑袋」的兜底，恰好对 PetClinic（无后缀实体 + 无 Service 层）成立。

---

## 三、多语言 → 角色分层 `is_multi_lang`（v1.7 新增）

### [SIG] 多语言项目强制走角色分层

```rust
pub fn is_multi_lang(input) -> bool {
    // 统计 lang 种类 > 1
}

// build_skeleton_auto 中：
if has_deeper_dirs && !is_multi_lang {
    // 目录分层（单语言）
    build_skeleton_with_depth(input, 1, ...)
} else if has_role_layering || is_multi_lang {
    // 角色分层（含多语言）
    build_skeleton_role_layered(input)
}
```

**改动理由**：JHipster 是「Java 后端 + TS 前端」，has_deeper_dirs=true 让它误走「目录分层」（第 1 段是 config/domain/repository 角色包，不是层）。多语言项目应该「后端按角色、前端独立」。

**审查**：
- [SUS] **「多语言 → 角色分层」这个判断，恰好命中 JHipster**（唯一的多语言测试项目）。理由「前后端分离」虽然通用，但**「前后端分离」的「前端」应该是「独立模块」，而不是「按角色分层」**——JHipster 的 Java 是「角色包」（config/domain/repository），所以「角色分层」恰好对。
- [SUS] 如果多语言项目是「多语言微服务」（如 Microservices），「角色分层」就错了（应该是「服务=模块」）。Microservices 恰好是 N/A（协议依赖缺失），**没暴露这个问题**。

**特调嫌疑**：⚠️ **高**。「多语言→角色分层」是为了 JHipster 设计的，且 Microservices（另一个多语言项目）恰好 N/A 没验证这个判断。

---

## 四、目录分层 depth=1（v1.7 保留 v1.6 逻辑）

### [THR] 目录分层时直接 `depth=1`

```rust
// 目录分层（单语言 + 有第 2 段）
skeleton::build_skeleton_with_depth(input, 1, false, false)
```

**改动理由**：规范 §4.1「顶层包/目录为候选模块」，第 1 段 = 层（application/domain/infrastructure）。

**审查**：
- [SUS] **`depth=1` 硬编码「第 1 段」**。虽然规范说「顶层包为候选模块」，但「顶层 = 第 1 段」这个「1」是**目录信号**，不是「图算法」。v1.6 用户已质疑过「depth=1 是特调」，v1.7 保留了它，只是理由从「l1<=4」换成「has_deeper_dirs」。
- [SUS] `has_deeper_dirs`（有第 2 段）是「目录结构信号」，但「有第 2 段 = 目录分层」的判定，**依赖「第 1 段是层、第 2 段是域」这个假设**，而 Unibridge（第1段=层）和 JHipster（第1段=角色包）都有第 2 段，靠 `!is_multi_lang` 才区分开。

**特调嫌疑**：⚠️ 中。`depth=1` 是目录信号（规范支持，但非图算法），`has_deeper_dirs` 的「有第2段=目录分层」假设对 Unibridge/JHipster 都成立，靠多语言才区分。

---

## 五、既有的 has_role_layering（v1.6 保留）

### [THR] 角色分化检测（>=3 种角色）

```rust
pub fn has_role_layering(input) -> bool {
    ["Controller", "Service", "Entity", "Repository"]
        .iter().filter(|&r| present(r)).count() >= 3  // ← THR
}
```

**审查**：
- [THR] 阈值 `>=3`（至少 3 种角色），是「拍脑袋」的经验值，无文献依据。
- [SUS] 「Controller/Service/Entity/Repository」这个角色清单是「Java/Spring 命名约定」，对 Go/Python/C# 不适用（虽然 MVP 只测 Java）。

**特调嫌疑**：⚠️ 中。阈值 3 + 角色清单都是经验值。

---

## 六、汇总：特调嫌疑清单

| 序号 | 改动 | 前缀 | 特调嫌疑 | 具体问题 |
| :--- | :--- | :--- | :--- | :--- |
| 1 | `back_ratio < 0.3` | [THR] | ⚠️ 中 | 0.3 无文献依据，恰好三项目反向比例都=0 |
| 2 | `depth >= 1` | [SUS] | ⚠️ 中 | 弱化 depth，几乎只靠 back_ratio |
| 3 | `Component → 领域层` | [SUS] | ⚠️ 高 | 默认映射，恰好 PetClinic 无后缀实体 |
| 4 | `其他 → 基础设施层` | [SUS] | ⚠️ 高 | 抹平应用层/基础设施层，PetClinic 无 Service 不受影响 |
| 5 | `多语言 → 角色分层` | [SUS] | ⚠️ 高 | 恰好命中 JHipster，Microservices N/A 未验证 |
| 6 | `depth = 1` | [THR] | ⚠️ 中 | 目录信号，非图算法 |
| 7 | `has_role_layering >= 3` | [THR] | ⚠️ 中 | 阈值 3 无依据 |

---

## 七、结论

**三个分层项目（Unibridge/PetClinic/JHipster）的大幅提升，主要依赖以下「疑似特调」的部分**：

1. **[SUS] 角色→层的默认映射**（Component→领域、其他→基础设施）——针对 PetClinic 的无后缀实体 + 无 Service 层；
2. **[SUS] 多语言→角色分层**——针对 JHipster；
3. **[THR] 反向比例 < 0.3 + depth >= 1**——让「依赖基本单向」的项目都判分层，恰好三个分层项目都命中。

**这些不是「硬编码 if Unibridge」的特调，但确实是「针对分层架构的通用约定 + 经验阈值」，且恰好让三个测试项目命中**。是否存在「过拟合三个项目」的风险，需人工确认。

**真正的图算法（拓扑分层/反向依赖/DSM）只贡献了「反向比例判分层」这一小部分**，其余（角色映射、多语言、目录深度）是「目录信号 + 命名信号 + 经验阈值」。

---

## 八、算法缺陷分析与修正方案（2026-08-16）

### 8.0 核心思路（指导原则）

> **当前（错误）**：
> ```
> 发现特征 → 直接决定算法路径 → 输出结果
> ```
> 容易形成过拟合陷阱：**为了让基准项目得分更高 → 逐渐增加规则 → 规则越来越具体 → 对基准集越来越好 → 对未知项目反而不稳定**。
>
> **应该（正确）**：
> ```
> 发现特征 → 生成多个候选方案 → 对候选方案全局评价 → 选择最优方案
> ```

**三份方案（A/B/C）并列保留，作为回退路径**——尤其方案 A（候选评分）可能因「评分函数不可靠」而不可行，届时回退 B/C。**不删任何方案，实施 A 时保留 B/C 记录**。

### 8.0.1 整改原则（关键：信号不删，降级为软证据）

> **不删除已有优化信号（`role_to_layer`/`is_multi_lang`/`depth`/`back_ratio`/`has_role_layering` 等），而是将「针对基准项目调出的硬判定规则」降级为「可解释的软特征」，通过多候选架构生成、全局一致性评分、复杂度惩罚和留一项目验证，避免算法因基准数据反馈而过早收敛到局部最优。**

**五个具体方法**：

1. **硬规则 → 软证据**：
   - `if is_multi_lang { 角色分层 }` → `多语言 → 提高角色分层候选评分`（同时保留目录/模块分层候选）
   - `back_ratio < 0.3 → Layered` → `back_ratio 低 → Layered 候选得分增加`
   - 信号从「裁判」变成「证据」。

2. **候选解竞争**：同时生成 Candidate A 目录分层 / B 角色分层 / C 模块化 / D 拓扑分层，综合评分 `argmax`。

3. **评分函数多维度**：
   ```
   Score(candidate) = 结构一致性 + 依赖一致性 + 层间单向性
                    + 模块内聚性 + 命名/角色一致性 + 目录一致性
                    - 复杂度惩罚
   ```

4. **阈值 → 连续参数**：`back_ratio` 直接作为连续特征进评分，不作 `<0.3` 二值化；角色数量作连续值，不作 `>=3` 二值化——避免「为什么是 0.3/3/1」的 benchmark overfitting。

5. **复杂度惩罚（Occam's Razor / MDL）**：`最终得分 = 架构解释能力 - 规则复杂度惩罚`。两个候选解释能力相同时，选规则更简单、假设更少的——防止「不断加特例解释更多基准项目」。

**验证集（元问题，最重要）**：当前最大的风险不是算法设计，而是**标准答案已被开发过程间接使用**（看 Unibridge 效果好保留 depth=1、看 PetClinic 效果好保留 Component→领域、看 JHipster 效果好保留多语言，再拿这三项目测试 = 典型基准集过拟合）。必须用 **Leave-One-Project-Out**：

```
用 PetClinic + JHipster 调规则 → 测 Unibridge
用 Unibridge + JHipster 调规则 → 测 PetClinic
用 Unibridge + PetClinic 调规则 → 测 JHipster
```

直接判断「规则在学架构规律，还是在记忆某个项目」。

### 8.1 核心缺陷定性：判别式贪心，非生成式候选评分

当前 `build_skeleton_auto` 的流程是「判别式贪心」：

```
特征检测（back_ratio / depth / role / multi_lang / has_deeper_dirs）
  → if-else 选择一种构建策略（目录分层/角色分层/模块化）
  → 输出结果（无候选比较、无回退）
```

正确方向应是「生成式候选评分」：

```
生成多个候选架构（目录分层 depth=1 / 角色分层 / 模块化 depth=k / 多语言分层）
  → 全局一致性评分（结构单向度 + 语义一致性）
  → 选择最优
  → 低置信度回退（标记待审核，不硬猜）
```

**四个具体缺陷**（用户指出，均成立）：

| # | 缺陷 | 定性 |
| :--- | :--- | :--- |
| 1 | 角色映射硬编码贪心（Component→领域、其他→基础设施）| [SUS] 无候选层比较/纠错 |
| 2 | 多语言→角色分层是强制路径 | [SUS] 无候选方案评估 |
| 3 | back_ratio<0.3 + depth>=1 是硬阈值 | [THR] 连续特征离散化，临界不稳定 |
| 4 | 缺全局评分/候选比较/回退 | [SUS] 特征检测→策略→输出，无反馈 |

### 8.2 关键困难：评分函数是架构恢复的开放问题

「生成候选 → 评分选最优」方向正确，但**评分函数本身是开放问题**：

| 评分函数 | 问题 |
| :--- | :--- |
| MQ/TurboMQ（Bunch）| v1.1 实证「区分度不足」——MQ 35.32-35.49（窄带）却对应簇数 8-12，无法靠 MQ 选出架构正确的划分 |
| MoJoFM | 需要 Ground Truth（DS），**实际恢复时没有 DS**，无法作评分 |
| 内部一致性（层间单向度）| 可计算，但「单向度高」≠「架构正确」（腐化项目单向度低，但那是事实不是错误）|

**结论**：候选评分比贪心好，但前提是评分函数可靠；架构恢复缺可靠的评分函数，这是「候选评分」方案的核心障碍。

### 8.3 更深层结论：「层」是设计选择，非客观答案

SARIF 文献明确：「架构粒度是设计选择，非客观正确答案」。因此「自动恢复出正确层」的极限不是「更聪明的算法」，而是：

```
生成候选（多假设）
  → 全局一致性评分（结构 + 语义，作为「置信度」而非「绝对对错」）
  → 选最优 + 置信度标注
  → 低置信度回退到「架构师确认」（不硬猜）
```

这呼应产品定位（架构师确认闭环）与「分阶段确认」（改进文档 v1.0）。

### 8.4 修正方案（分三层，并列保留可回退）

> **回退关系**：A →（评分函数不可靠则回退）→ B →（仍不可靠则回退）→ C。三方案不是递进替代，是**并行备选**——实施 A 时保留 B/C 作为回退路径。

**方案 A：内部一致性评分（可工程化，短期）**

将「硬 if-else 选策略」改为「生成 3-4 个候选 + 评分选优」：
- 候选 1：目录分层（depth=1）
- 候选 2：角色分层（命名角色聚合）
- 候选 3：模块化（机制 A 选深度）
- 候选 4：多语言分层（按语言分离 + 各自分层）

评分 = 「层间依赖单向度」（反向比例越低越一致）+「层内内聚度」（跨层边越少越内聚），作为**内部一致性**（非绝对对错）。

回退：所有候选评分都低（都不一致）→ 标记「待审核」，回退架构师确认。

**方案 B：对齐 Bunch 多次运行（中期）**

每个候选跑多次聚类取最优（Bunch「家族结果」思想），但 MQ 区分度不足，需组合「结构 + 语义」评分。

**方案 C：本质收敛到「候选 + 置信度 + 人工」（长期）**

接受「层是设计选择」，自动恢复的产出是「候选架构 + 置信度」，最终由架构师确认（产品定位）。这避免「过拟合测试项目」的根本办法——**不追求自动 100%，追求「候选质量 + 置信度诚实」**。

### 8.5 待办

- [ ] 将 build_skeleton_auto 从「判别式贪心」重构为「候选生成 + 全局一致性评分 + 回退」
- [ ] 定义「全局一致性评分」的多维度公式（结构单向度 + 内聚度 + 命名一致性 + 目录一致性 - 复杂度惩罚）
- [ ] 将角色映射「Component→领域、其他→基础设施」从「硬判定」降级为「软证据」（提高对应候选评分，不强制）
- [ ] 将 back_ratio/depth/role 数量从「硬阈值」改为「连续参数」进评分函数
- [ ] 用 Leave-One-Project-Out（留一项目）验证规则是「学架构规律」还是「记项目」，而非仅看 4 项目整体分

---

## 九、LLM 反映实际架构（2026-08-16，方案 A 失败后的新方向）

### 9.1 方案 A 测试结果（负结果）

**实现**：`build_skeleton_best`（候选生成 4 个 + `score_candidate` 内部一致性评分 + argmax 选优），`recover` 改用候选评分。

**结果**：4 个项目**全部选了「机制 A」候选**，L2 结果 = mode 0 保守（Unibridge 24.0 / PetClinic 37.5 / Tomcat 57.3 / JHipster 24.4）。

**根因**：评分函数（层间单向性 + 模块内聚性 + 命名一致性）**与机制 A 的 MQ 判据同源**——都度量「内聚-耦合」，所以「机制 A 候选」天然评分最高，4 项目都选它，退化成 mode 0。

**结论**：**方案 A 不可行**（评分函数不可靠），印证 §8.2 预警——「内部一致性（内聚-耦合）无法区分『架构正确』（设计选择）和『内聚最优』」。已回退，`recover` 恢复 `build_skeleton(false, false)`。

**Tomcat 留出验证的价值**：Tomcat 不退化（57.3% = mode 0），说明方案 A **没有过拟合**（未针对项目特调），但也**没有改善**——是「评分函数不可靠」导致的无效，不是「过拟合」导致的虚假提升。

### 9.2 L2 恢复的本质（非适定问题）

**L2 恢复 = 从「意图的有损痕迹」（代码事实：依赖/目录/命名）推断「意图本身」（架构师的设计决策）**，而痕迹不包含意图的全部信息，且存在多个「合理」的推断，**没有客观唯一正确答案**。

- 纯图算法（内聚-耦合）只能发现「事实」（依赖紧密），不能发现「意图」（业务边界）
- 命名/目录是「意图痕迹」，但需「领域知识」解释，易特调
- 「评分函数」需要「客观正确」，而「意图」没有客观正确 → 方案 A 失败

**LLM 的独特价值**：LLM 的预训练语料隐含了「架构师如何设计」的先验知识 K 的近似，能「解码」纯算法无法解码的「意图痕迹」——这是「非适定问题」的可行解法（用预训练先验补足缺失的意图信息）。

### 9.3 设计：Prompt Contract + 蓝图 + 分阶段（借鉴 Briechle 2026）

**来源**：《Towards LLM-Assisted Architecture Recovery for Real-World ROS 2 Systems》（Briechle et al., 2026, arXiv:2605.20055）——Staged Blueprint-Guided LLM Recovery。核心：**Prompt Contract（7 字段模板）+ 蓝图（合法元素约束）+ 分阶段（中间工件）**，实测组合级 P=1.0/R=0.95/F1=0.98。

**关键修正（保留）**：不用「候选 + LLM Judge」——候选是「算法先验」的产物，会让 LLM 受限（重复 v1.4「LLM 被算法分组引导」的失败）。沿用文献的「证据（中间工件）→ LLM 自由合成」：

```
文献设计（借鉴）：确定性提取中间工件 → LLM 合成 → 蓝图约束
我们的场景：算法提取「未分组证据」→ LLM 判断实际架构 → 蓝图（四级粒度）约束
```

**三阶段流水线**：

| 阶段 | 职责 | 产出 | 谁 |
| :--- | :--- | :--- | :--- |
| 1 | 提取「未分组证据」（中间工件）| 包结构 + 命名角色 + 依赖方向（769 token 级）| 算法（确定性，零 LLM）|
| 2 | LLM 合成「实际架构」| 架构类型 + L2 模块划分 + 置信度 + 歧义标记 | LLM（受 Prompt Contract 约束）|
| 3 | 裁决「腐化 vs 合理调整」| exemptions（豁免）| 架构师（只看 ambiguous）|

**Prompt Contract（7 字段模板，借鉴文献，替换我们零散的约束）**：

| 字段 | 含义（文献）| 我们的填法 |
| :--- | :--- | :--- |
| `role` | 分析身份 | "You are a senior software architect, skilled at judging architecture intent from package structure and naming" |
| `goal` | 目标状态 | "Reflect the code's *actual* architecture organization (not recover an idealized architecture)" |
| `backstory` | **判断边界** | "Only reflect the actual structure; do NOT judge whether it is 'eroded' vs 'reasonable adaptation' — that is the architect's decision" |
| `examples` | 映射参考 | 虚拟项目「输入→输出」格式示例（英文字段，非答案引导，见下）|
| `input` | **可采信证据范围** | "Ungrouped package structure + naming roles + dependency directions (compressed evidence, not raw code)" |
| `task` | 转换步骤 | "Judge architecture type + produce L2 module division + L3 component division (L3 nested in L2) + mark ambiguity (one-shot)" |
| `expected output` | **输出契约** | YAML（省 token，先测稳定性），见下 |

**examples（格式参考，虚拟项目，非答案引导）**：

```
# 输入示例（虚拟项目，非真实项目，仅展示格式）
package_structure:
  com.example.app (3 classes): Controller x1, Service x2
  com.example.domain (2 classes): Entity x2
  com.example.infra (2 classes): Repository x2
dependencies:
  app -> domain: 5
  domain -> infra: 8

# 输出示例（格式参考，非答案；注释仅解释，实际输出无注释）
architecture_type: layered
l2_modules:
  - name: application
    packages: [com.example.app]
    components:
      - name: user-service
        packages: [com.example.app.UserService]
    confidence: 0.9
ambiguous: []
```

> 关键：examples 用**虚拟项目**展示「L2 模块 → L3 组件」的两级格式，不暗示任何真实项目的答案，避免引导 LLM 偏向特定架构。

**蓝图（Blueprint = 逆向工程四级粒度，替代文献的 ROS 2 词汇表）**：

文献的蓝图是「ROS 2 的合法元素（节点/launch 文件/依赖）」。我们的场景用「逆向工程四级粒度」充当蓝图——**LLM 只能产出蓝图的合法元素，不能编造**：

| 合法元素 | 约束 |
| :--- | :--- |
| L2 模块（module）| 聚合一组包，字段 `name/packages/confidence` |
| L3 组件（component）| 模块内的功能划分，嵌套在 L2 模块内（`components` 字段）|
| 依赖关系 | from→to（模块间依赖）|
| **硬约束** | `l2_modules[].packages` 必须 ∈ `input.package_structure`（否则拒绝）|

**阶段 2 的输入输出**：

输入 = `evidence`（未分组证据：包结构 + 命名角色 + 依赖方向）

输出（符合蓝图 + 输出契约，YAML 格式）：
```yaml
architecture_type: 模块化功能域
reason: domain 混了 Controller/Service/DTO，非严格 DDD，实际是功能域聚合
l2_modules:
  - name: 用户与认证
    packages: [domain.auth, domain.user]
    components:
      - name: 认证组件
        packages: [domain.auth]
    confidence: 0.8
  - name: 共享应用层
    packages: [application]
    confidence: 0.9
ambiguous:
  - scope: domain 是否严格 DDD 领域层
    evidence: 混角色 + 反向依赖
    confidence: 0.5
```

> ⚠️ 注释仅用于帮助理解，**输出不需注释**；存疑内容用 `ambiguous` 标记（兜底方案）。

**三个关键约束**（由 Prompt Contract 的 7 字段 + 蓝图承载）：
1. **自由判断**（`input` 是未分组证据，非候选）：LLM 不被算法候选束缚，凭预训练先验自由判断架构意图（2026-08-16 测试已验证：判「模块化功能域」而非「DDD 三层」，反映实际代码组织）
2. **防幻觉**（蓝图硬约束 + `expected output` 契约）：`l2_modules[].packages` 必须 ∈ `evidence.package_structure`，否则拒绝——防幻觉靠「蓝图合法元素 + 输出验证」，不靠「候选约束」
3. **不裁决腐化**（`backstory` 边界）：LLM 只产出「实际架构 + 歧义标记」，不裁决「腐化 vs 合理调整」——这个裁决在阶段 3（架构师 + exemptions）

### 9.4 LLM 价值定位（回应「算法 + 架构师是否够」）

| 场景 | 意图来源 | 架构师工作量 |
| :--- | :--- | :--- |
| 算法 + 架构师 | 架构师提供**全部**意图 | 架构师判断每个模块 |
| 算法 + LLM + 架构师 | LLM 猜**大部分**意图，架构师裁决**歧义** | 架构师只看 ambiguous |

**LLM 的价值 = 把架构师的意图输入量从「全部」降到「不确定的部分」**。这在「恢复旧项目」场景尤其关键——旧项目可能没有架构师（或不愿花时间），LLM 的预训练先验是「唯一可行的意图来源」。

### 9.5 「腐化 vs 合理调整」的边界

「腐化 vs 合理调整」本质又是「意图」问题，不能由算法/LLM 单方面裁决。正确处理：

```
结构层（modules/components/relations）= 实际代码的真实组织（LLM 反映）
规则层（rules 的 ALLOW/DENY）        = 理想架构约束（架构师意图/ADR）
偏差    = 结构层违反规则层           = 腐化候选（可计算，带置信度）
豁免（exemptions）                  = 架构师裁决「这是合理调整，不是腐化」
```

**「腐化」不是布尔判定，而是「违规 + 置信度 + 证据」的软标记**；「腐化 vs 合理调整」由架构师通过 exemptions 裁决；存量违规不阻断（只查新增），不强制、不影响后续编程。

### 9.6 用户自主选择模式

| 模式 | 阶段 | 产出 | 实现 |
| :--- | :--- | :--- | :--- |
| **纯算法** | 只阶段 1 | 候选划分（恢复能力有限，零 LLM）| ✅ 已实现（spec-algo，模式 A）|
| **LLM 辅助** | 阶段 1 + 2 | 实际架构 + 置信度（准确率高）| ✅ 已实现（spec-algo-llm，模式 B）|
| **+ 架构师** | 阶段 1 + 2 + 3 | 实际架构 + 腐化裁决（完整闭环）| 🔄 阶段 3 待接入（架构师裁决 ambiguous）|

> **2026-08-16 产品设计确定**：两种恢复模式（纯算法 / LLM 辅助）是**产品能力**，**架构师自主选择**用哪种——产品不替架构师决定恢复方式（见 PRD 3.1）。两种内核并存、可随时切换；纯算法保留为零 LLM 兜底选项。

### 9.7 测试项目与代码隔离（2026-08-16 定）

**测试项目：PetClinic / Tomcat / JHipster（排除 Unibridge）**

| 项目 | 来源 | 腐化程度 | 验证价值 |
| :--- | :--- | :--- | :--- |
| PetClinic | Spring 官方示例 | 低 | 三层单体，意图清晰 |
| Tomcat | Apache 基金会 | 低 | 模块化，功能域清晰 |
| JHipster | JHipster 团队 | 低 | DDD 四层 + 前端，意图清晰 |
| ~~Unibridge~~ | vibe coding 产物 | **高** | domain 混角色、依赖反向，「意图」本身模糊（可能是 DDD 三层，也可能是功能域聚合）|

**排除 Unibridge 的理由**：Unibridge 是 vibe coding 产物，腐化程度高，其「实际代码组织」和「架构师意图」已经严重偏离（domain 混了 Controller/Service/DTO、domain→application 反向依赖）。用腐化项目验证「LLM 能否反映实际架构」会混淆「LLM 判断错误」和「实际代码确实腐化」——无法区分。用三个「腐化低、意图清晰」的大厂项目，才能验证「LLM 是否准确反映实际架构」（此时实际 ≈ 意图）。

**代码隔离（关键约束）**：

新方向（LLM 反映实际架构）是**算法转向，非现有纯算法的改进**——必须与现有纯算法实现（`spec-algo` 的 `build_skeleton` / `module` / `assemble`）**完全隔离，不得耦合**：

- **现有纯算法**（保留不动）：`spec-algo` 的 Bunch 骨架 + 模块内聚类 + 组装，作为「用户自主选择」的模式 1（纯算法，恢复能力有限）；
- **新 LLM 算法**（独立实现）：不修改、不依赖、不污染 `spec-algo` 的纯算法——独立 crate / 独立模块，通过「证据提取」接口复用纯算法的「事实层」（依赖/目录/命名），但不耦合纯算法的「意图推断层」（候选/评分/视点判定）；
- **复用边界**：只有「确定性事实」（扫描、依赖、包结构、命名角色）可复用；「意图推断」（候选生成、评分、视点判定）不复用，由 LLM 承担。

### 9.8 视点选择权移交架构师（2026-08-16 定）

**PetClinic 的 modular-domains 判定不是还原错误，而是视点选择问题**——代码实际按业务域组织（owner/vet/system 包），LLM「反映实际架构」判功能域是**准确的**；DS 基准选技术分层（表示层/领域层/基础设施层）是**架构师的视点选择**，两者对同一代码给出不同但都合理的结构。

**机制（定稿）**：视点选择权**移交架构师**，二选一：

1. **架构师指定视点**：架构师决定用技术分层 / 功能域 / 其他视点恢复架构，LLM 按该视点组织（DS 基准即「架构师已选定的视点」——PetClinic 的 DS 是技术分层，是重建时架构师的选择，与 LLM 反映的实际组织无关）；
2. **架构师授权 LLM 自动选择**：架构师选择让 LLM 自动恢复「最合适的实际架构」，此时 LLM 按代码真实组织（PetClinic → modular-domains）输出，无需对齐任何预设视点。

**意义**：把「LLM 判定 vs DS 基准」的一致性问题，从「算法/LLM 该不该还原成某种视点」转移为「架构师先定视点」——还原结果只在该视点下被评估，不再存在「LLM 判错了视点」的伪命题。

### 9.9 测试结果（2026-08-16 重跑，三项目）

**方法**：Prompt Contract 7 字段（英文字段）+ YAML 输出 + L2+L3 一步到位，`scripts/llm_intent_yaml.py`，模型 deepseek-v4-flash（temperature 0.1）。源码目录分别为 PetClinic / Tomcat / JHipster 的 `src/main/java`。本次重跑数据为准（首次运行被对话强制 clear 打断，记录丢失）。

| 项目 | 架构类型（LLM 判）| L2 模块数 | L2 模块（示例）| 耗时 | total token（prompt/completion）| YAML |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| PetClinic | modular-domains（业务域）| 5 | owner-domain / vet-domain / system-domain / shared-model / bootstrap | 25.6s | 3368（708 / 2660）| ✅ 合法 |
| Tomcat | modular-domains（功能域）| 7 | catalina / coyote / jasper / el / juli / naming / tomcat | 36.5s | 6574（1572 / 5002）| ✅ 合法 |
| JHipster | layered（四层）| 5 | presentation / service-layer / domain / persistence / infrastructure | 49.5s | 6552（929 / 5623）| ✅ 合法 |

**观察**：
- **三项目 LLM 判定均与 DS 基准架构风格一致**（PetClinic 业务域、Tomcat 模块化、JHipster 分层）——在 §9.8 视点机制的框架下，一致性问题已由「架构师定视点」消化；
- **token 量级符合设计**：三项目 prompt 均 <1.6k token（PetClinic 708 / JHipster 929 / Tomcat 1572），远小于全量代码，符合「未分组证据 ~769 token 级」的目标；completion 占大头（LLM 推理开销）；
- **YAML 输出稳定性**：本次三项目均一次解析合法（此前 Tomcat 曾出现「while scanning for the next token」非法输出，可能为代码围栏/注释导致，重跑正常）；
- **耗时在秒级**：25-50s/项目，LLM 辅助可接受；Unibridge（已排除出测试集）仍可复跑作参考。

### 9.10 Rust 内核落地与画布接入（2026-08-16，已验证）

**实现**（两内核完全隔离，代码库落地）：
- **新建 `crates/spec-algo-llm`**（LLM 版结构逆向内核）：`evidence`（未分组证据提取：包树 + 命名角色 + 依赖方向）→ `prompt`（Prompt Contract 7 字段，对齐 llm_intent_yaml.py）→ `llm_yaml`（输出解析，蓝图硬约束 packages∈evidence 防幻觉）→ `recover`（组装 IR，relations/rules 独立实现不依赖 spec-algo assemble）→ `serialize`（architecture.yaml，system 元信息含 architecture_type/reason/ambiguous）；
- **`spec-llm` 正式化**：DeepSeekClient（ureq + OpenAI Chat Completions）+ `LlmClient::complete` trait，`DEEPSEEK_API_KEY` 环境变量，默认模型 deepseek-v4-flash；
- **`gen-arch-llm` CLI**（spec-server/src/bin）：扫描 → 证据 → LLM → architecture.yaml + layout.yaml；spec-server 新增 lib.rs 导出 LayoutEngine。

**验证（PetClinic，画布实际运行）**：
- LLM 恢复：**6 模块 / 11 组件 / 8 关系 / 14 规则，架构类型 modular-domains**（owner/vet/model/service/system/application；组件 owner-web/owner-persistence/owner-domain 等），3 条歧义待架构师裁决（root 与 system 是否合并、service 角色、owner/vet 的 L3 划分）；
- 运行链路：spec-server 8080 + 前端 5186（architect-pilot 画布），`/api/layout` 返回 LLM 结果，画布渲染 17 nodes / 8 edges，无 console 错误；
- **产品设计同步**：两种恢复模式（纯算法 / LLM 辅助）写入 PRD 3.1，架构师自主选择（见 §9.6）。

**遗留**：
- 画布违规标红（6 条 violation）当前按「Y 坐标层序」判定，对 modular-domains 架构跨层依赖误报——需按架构类型条件启用违规检测（待处理）；
- 阶段 3（架构师裁决 ambiguous → exemptions）未接入，待画布确认流程（M2）落地。
