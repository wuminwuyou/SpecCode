---
type: design
---
# SpecCode Desktop IDE — Frontend Design Specification

> **Document Type:** Frontend Visual Design / Implementation Guide
> **Target:** Web-based Desktop IDE / Electron-like Workspace
> **Design Reference:** Current SpecCode three-column desktop UI design
> **Primary Style:** Cursor / VS Code / Claude Code / Codex Desktop inspired, but oriented toward **Architecture-as-Code + Agent-driven development**
> **Implementation:** React + TypeScript + Tailwind CSS
> **Theme:** Dark-first, professional developer tooling aesthetic

---

## 1. Design Goals

SpecCode 的前端不是传统 SaaS Dashboard，而应该表现为一个**长期工作的开发工作台（Developer Workspace）**。

核心体验：

```text
┌───────────────────────────────────────────────────────────────┐
│ Window / Workspace Header                                     │
├───────────────┬───────────────────────────────┬───────────────┤
│               │                               │               │
│ Project       │                               │               │
│ Explorer      │      Integrated Workspace     │     Agent     │
│               │                               │     Panel     │
│ 文件 / 目录    │  Code / Architecture / Spec  │               │
│ 规约 / 基线    │                               │ Task / Chat   │
│ 统计           │                               │ Code Agent    │
│               │                               │               │
├───────────────┴───────────────────────────────┴───────────────┤
│ Status Bar                                                     │
└───────────────────────────────────────────────────────────────┘
```

设计原则：

1. **不要做成传统 Web Admin Dashboard**
2. **不要使用明显的 Card Grid SaaS 风格**
3. **不要使用过大的圆角**
4. **不要使用明显的渐变背景**
5. **不要让 Agent 面板抢占代码工作区**
6. **强调信息密度，但保持良好的视觉层级**
7. **视觉上优先接近 Cursor / VS Code，而不是 Notion / Linear**
8. 所有 UI 都应该服务于“开发 → 架构 → Agent”工作流

---

# 2. Overall Layout

采用固定三栏布局：

```text
┌──────────────┬─────────────────────────────┬────────────────────┐
│              │                             │                    │
│   Explorer   │      Main Workspace         │    Agent Panel     │
│              │                             │                    │
│   19%        │           61%               │        20%         │
│              │                             │                    │
└──────────────┴─────────────────────────────┴────────────────────┘
```

推荐比例：

```css
--explorer-width: 19%;
--workspace-width: 61%;
--agent-width: 20%;
```

在 1440px 宽度下：

```text
Explorer    ≈ 270px
Workspace   ≈ 875px
Agent       ≈ 295px
```

允许用户拖拽调整：

```text
Explorer      220px ~ 420px
Agent         280px ~ 520px
```

中央 Workspace 自动填充剩余空间。

---

# 3. Global Visual Language

## 3.1 Color System

整体采用**近黑色而不是纯黑色**。

### Application

```text
App Background:
#0D1117

Panel Background:
#11161D

Elevated Panel:
#161B22

Editor Background:
#0D1117

Hover:
#1C232D

Active:
#212936

Border:
#30363D

Subtle Border:
#21262D
```

不要使用：

```text
#000000
#FFFFFF
```

作为大面积背景或正文颜色。

---

## 3.2 Text Colors

```text
Primary:
#E6EDF3

Secondary:
#8B949E

Tertiary:
#6E7681

Disabled:
#484F58
```

文字层级：

```text
Primary      → 标题 / 文件名 / Agent 正文
Secondary    → 描述 / metadata
Tertiary     → 辅助信息
Disabled     → 不可用状态
```

---

# 4. Semantic Accent Colors

颜色必须具有明确语义，不应该为了装饰而使用。

| Semantic | Color     | 用途                     |
| -------- | --------- | ---------------------- |
| Primary  | `#3B82F6` | 当前工作区、选中状态             |
| Success  | `#3FB950` | 成功、允许、通过               |
| Warning  | `#D29922` | Warning、可疑依赖           |
| Error    | `#F85149` | Architecture Violation |
| Info     | `#58A6FF` | 信息提示                   |
| Purple   | `#A371F7` | Infrastructure / Agent |
| Cyan     | `#56D4DD` | Architecture / System  |

建议：

> **蓝色是产品主色，其他颜色只承担语义。**

不要让整个 UI 到处出现蓝色发光。

---

# 5. Border & Radius

整体采用 IDE 风格的克制边界。

```text
Panel Border:
1px solid #30363D

Input Border:
1px solid #30363D

Active Border:
1px solid #3B82F6
```

圆角：

```text
Window-level:
0px

Panel:
0px

Input:
4px ~ 6px

Button:
4px ~ 6px

Small Badge:
4px
```

**不要使用 16px / 20px / 24px 的大圆角卡片。**

这会使产品从 IDE 变成 SaaS Dashboard。

---

# 6. Top Application Bar

顶部高度：

```text
44px ~ 48px
```

结构：

```text
┌───────────────────────────────────────────────────────────────┐
│  ● ● ●   SpecCode       ← →       [ Workspace / Project ]    │
└───────────────────────────────────────────────────────────────┘
```

左侧：

```text
SpecCode
```

不要使用大型 Logo。

项目切换区域位于顶部中央：

```text
[ 📁 spec-server ▼ ]
```

右侧可以提供：

```text
+
Layout
...
```

但不要放大量功能按钮。

---

# 7. Left — Project Explorer

左侧完全采用 Cursor / VS Code 式资源管理器。

**删除传统 VS Code 左侧 Activity Bar。**

也就是说：

```text
错误：

Activity Bar
      +
Explorer
```

改成：

```text
Explorer
```

直接占据左侧整个高度。

---

## 7.1 Explorer Header

```text
资源管理器                              ···
```

高度：

```text
36px ~ 40px
```

标题：

```text
font-size: 13px
font-weight: 600
```

右侧只保留少量操作：

```text
...
```

---

# 8. Project Header

显示：

```text
SPEC-SERVER
~/Workspace/spec-server
```

推荐：

```text
SPEC-SERVER
```

使用：

```text
font-size: 12px
font-weight: 600
```

路径：

```text
font-size: 11px
color: #6E7681
```

---

# 9. File Tree

文件树是左侧最重要的区域。

示例：

```text
SPEC-SERVER

⌄ .speccode
   ⌄ .architecture
      architecture.yaml
      layout.yaml
      exemptions.yaml

      ⌄ baselines
         baseline-20250818.yaml

   rules.yaml

⌄ src
   ⌄ server
      ⌄ controller
         user_controller.py
         order_controller.py

      ⌄ service
         user_service.py
         order_service.py

      ⌄ domain
         model.py

      ⌄ infrastructure
         repository.py
         database.py

⌄ tests

.gitignore
README.md
pyproject.toml
```

---

## 9.1 Tree Item

高度：

```text
22px ~ 24px
```

缩进：

```text
16px
```

不要过度增加行距。

---

## 9.2 Active File

当前文件使用：

```text
background: #1F6FEB22
```

或者：

```text
background: rgba(56, 139, 253, 0.15)
```

左侧不要增加明显色条。

Active 状态：

```text
Text:
#E6EDF3

Icon:
#58A6FF
```

---

# 10. Explorer Bottom — Architecture Statistics

Explorer 底部固定一个轻量统计区域。

例如：

```text
────────────────────────

规约统计

组件                  42
关系                 128

违反规则                7
豁免                    3

基线                  ✓ 最新
```

不要使用 Dashboard Card。

正确：

```text
标签        数字
```

错误：

```text
┌─────────────┐
│  Components │
│      42     │
└─────────────┘
```

这是 IDE，不是数据大屏。

---

# 11. Center — Integrated Workspace

中央区域是整个产品的核心。

它不是单纯 Code Editor。

它应该支持：

```text
Code
Architecture
Specification
Rules
Baseline
Diff
```

---

# 12. Editor Tabs

中央顶部使用 VS Code / Cursor 风格 Tab。

```text
┌─────────────────────────────────────────────────────────────┐
│ architecture.yaml × │ user_service.py × │ 规则视图 ×        │
└─────────────────────────────────────────────────────────────┘
```

Tab 高度：

```text
42px
```

当前 Tab：

```text
background: #0D1117
border-top: 1px solid #3B82F6
```

非当前 Tab：

```text
background: #161B22
```

---

# 13. Workspace Modes

中央 Workspace 至少支持三个核心模式：

```text
Code
Architecture
Specification
```

但**不要做成三个独立页面**。

它们应该是同一个 Workspace 中的不同编辑器类型。

例如：

```text
user_service.py
```

打开：

> Code Editor

而：

```text
architecture.yaml
```

打开：

> Specification Editor

而：

```text
architecture.yaml → Architecture View
```

可以切换：

```text
Code | Visual
```

---

# 14. Architecture Visualization

架构可视化应该采用：

> 深色画布 + 低饱和语义色 + 极细连接线

而不是彩色流程图。

---

## 14.1 Canvas

```text
background:
#0D1117
```

可以使用非常弱的点阵：

```text
radial-gradient(
  #30363D 1px,
  transparent 1px
)
```

但透明度必须很低。

---

# 15. Architecture Layers

参考当前设计：

```text
server
service
domain
infrastructure
```

每一层使用独立的**低饱和语义色**。

例如：

```text
Server:
#3B82F6

Service:
#3FB950

Domain:
#D29922

Infrastructure:
#A371F7
```

注意：

**颜色主要用于边框、标题和少量 icon。**

不要给整个 Layer 填充纯色。

---

# 16. Architecture Node

例如：

```text
┌─────────────────────────┐
│  ◇ user_service         │
└─────────────────────────┘
```

Node：

```text
background:
#161B22

border:
semantic-color

radius:
5px
```

尺寸：

```text
padding: 8px 14px
```

不要使用巨大卡片。

---

# 17. Dependency Edges

普通依赖：

```text
#8B949E
```

跨层依赖：

```text
#6E7681
```

违规依赖：

```text
#F85149
```

违规边可以：

```text
stroke-width: 1.5px
```

而不是非常粗的红色箭头。

---

# 18. Architecture Toolbar

Canvas 顶部提供：

```text
[布局：分层 ▼]
[视图选项]
[显示 ▼]
[导出 ▼]
         [适应画布] [100%] [-] [+]
```

按钮全部使用：

```text
background: transparent
border: #30363D
height: 28px
```

---

# 19. Bottom Panel

中央 Workspace 底部采用 VS Code 风格 Bottom Panel。

Tabs：

```text
问题 7
输出
终端
规约校验
```

高度：

```text
280px ~ 340px
```

允许拖动调整。

---

# 20. Violation Table

例如：

```text
规则ID    级别    类型          from → to
r-g-001   错误    GLOBAL DENY   infra → domain
r-g-002   错误    GLOBAL DENY   server → infra
r-l-023   警告    LOCAL ALLOW   service → domain
```

不要使用卡片。

使用：

> Table / List

因为这是 IDE Diagnostic。

---

# 21. Diagnostic Colors

```text
Error:
#F85149

Warning:
#D29922

Info:
#58A6FF

Success:
#3FB950
```

错误数字：

```text
问题 7
```

使用小型 Badge：

```text
background: #F8514920
color: #F85149
```

---

# 22. Right — Agent Panel

右侧 Agent Panel 是 SpecCode 与 Cursor 最大的差异点。

它不是一个普通聊天框。

它应该表现为：

> **Architecture-aware Development Agent**

---

# 23. Agent Header

```text
Agent 对话                         ↻   ···   ×
```

高度：

```text
42px
```

左侧：

```text
Agent 对话
```

右侧：

```text
New Chat
History
More
Close
```

---

# 24. Agent Conversation

对话不采用传统 IM 气泡风格。

更接近：

```text
Claude Code
Cursor Agent
Codex
```

也就是：

> 内容块 + Markdown + Tool Result + Code Diff

---

## User Message

靠右：

```text
┌─────────────────────────────────┐
│ 帮我分析当前架构的违规情况，并 │
│ 给出优化建议                     │
└─────────────────────────────────┘
```

背景：

```text
#21262D
```

---

## Agent Message

左侧：

```text
◉ SpecCode Agent

我已经分析了当前架构，发现 7 个问题。
```

然后使用结构化结果：

```text
分析结果

🔴 错误   3
🟡 警告   2
🔵 建议   2
```

---

# 25. Agent Response Blocks

Agent 不应该只输出文字。

支持：

### Analysis

```text
分析结果
```

### Architecture Diff

```diff
- service → infrastructure
+ service → domain
```

### Code Diff

```diff
- repository.save(entity)
+ service.save(entity)
```

### Tool Execution

```text
✓ 扫描项目
✓ 分析依赖
✓ 检查规约
○ 等待用户确认
```

### Action

```text
[应用修改]
[查看 Diff]
[拒绝]
```

---

# 26. Agent Task State

Agent 执行任务时必须有明确状态：

```text
Thinking
Analyzing
Editing
Running
Waiting for approval
Completed
Failed
```

视觉上使用非常克制的状态指示。

例如：

```text
● Analyzing architecture...
```

不要使用大面积 loading animation。

---

# 27. Agent Input

底部固定输入框：

```text
┌─────────────────────────────────┐
│ 输入消息，或输入 / 使用快捷命令 │
│                                 │
│ @ 引用    / 命令             ➤ │
└─────────────────────────────────┘
```

高度：

```text
80px ~ 110px
```

背景：

```text
#161B22
```

Border：

```text
#30363D
```

Focus：

```text
#3B82F6
```

---

# 28. Agent Command System

建议预留：

```text
/
```

命令：

```text
/analyze
/scan
/check
/fix
/refactor
/architecture
/rules
/baseline
/test
```

例如：

```text
/architecture analyze
```

或者：

```text
/fix r-g-001
```

这是后续 Agent 工作流的重要入口。

---

# 29. Agent Context System

Agent 应支持：

```text
@file
@folder
@architecture
@rule
@selection
@diff
```

例如：

```text
@architecture 分析为什么 domain 存在这些依赖
```

或者：

```text
@user_service.py 修复当前违规
```

视觉上使用：

```text
蓝色 Context Chip
```

---

# 30. Status Bar

底部高度：

```text
24px
```

类似 VS Code。

左：

```text
main
↻
✓ 7
△ 0
```

右：

```text
UTF-8
LF
YAML
SpecCode
🔔
```

背景：

```text
#0D1117
```

Border-top：

```text
#21262D
```

---

# 31. Typography

优先：

```text
Inter
SF Pro Display
-apple-system
BlinkMacSystemFont
Segoe UI
```

代码：

```text
JetBrains Mono
SFMono-Regular
Consolas
monospace
```

建议：

```text
UI:
13px

Secondary:
12px

Small:
11px

Editor:
13px ~ 14px

Heading:
14px ~ 16px
```

**不要使用 18px+ 的大型 Dashboard 标题。**

---

# 32. Iconography

使用统一的线性 Icon。

推荐：

```text
Lucide Icons
```

风格：

```text
stroke-width: 1.5 ~ 1.75
```

图标尺寸：

```text
14px
16px
18px
```

不要使用：

* Emoji 作为主要 UI Icon
* 彩色 3D Icon
* 大型渐变 Icon

---

# 33. Interaction Principles

## Hover

```text
background:
#161B22 → #1C232D
```

不要出现明显阴影。

---

## Focus

统一：

```text
border:
#3B82F6
```

或者：

```text
box-shadow:
0 0 0 1px rgba(59,130,246,.35)
```

---

## Selected

使用：

```text
rgba(56,139,253,.15)
```

而不是纯蓝背景。

---

# 34. Architecture-specific Interaction

这是 SpecCode 与普通 IDE 的核心区别。

当用户点击：

```text
user_service
```

应该出现：

```text
Node Selected
```

同时：

* 左侧文件树定位文件
* 中央架构图高亮节点
* Bottom Panel 显示相关规则
* Agent 可以自动获得当前上下文

形成：

```text
File
 ↓
Architecture Node
 ↓
Dependency
 ↓
Rule
 ↓
Agent
```

---

# 35. Cross-panel Highlight

这是必须实现的核心交互。

例如用户点击：

```text
r-g-001
```

系统同时：

```text
Explorer:
repository.py 高亮

Architecture:
infra → domain 边高亮

Diagnostic:
r-g-001 active

Agent:
显示该违规解释
```

形成统一上下文。

---

# 36. Responsive Strategy

这不是移动端 Dashboard，因此：

### ≥ 1440px

```text
Explorer + Workspace + Agent
```

完整三栏。

### 1200px ~ 1440px

Agent 缩小：

```text
Explorer 250px
Agent 300px
```

### < 1100px

允许：

```text
Hide Agent
```

中央区域优先。

### < 900px

不强制三栏。

改为：

```text
Explorer Drawer
Agent Drawer
Workspace Fullscreen
```

---

# 37. Dark Theme Priority

第一版本只需要把 Dark Theme 做到非常稳定。

推荐根变量：

```css
:root {
  --sc-bg: #0d1117;
  --sc-panel: #11161d;
  --sc-elevated: #161b22;

  --sc-border: #30363d;
  --sc-border-subtle: #21262d;

  --sc-text: #e6edf3;
  --sc-text-secondary: #8b949e;
  --sc-text-muted: #6e7681;

  --sc-primary: #3b82f6;

  --sc-success: #3fb950;
  --sc-warning: #d29922;
  --sc-error: #f85149;
  --sc-info: #58a6ff;

  --sc-purple: #a371f7;
  --sc-cyan: #56d4dd;
}
```

---

# 38. Tailwind Implementation Principle

不要在组件中大量直接写随机颜色：

```tsx
bg-[#151515]
text-[#888]
border-[#292929]
```

应该建立 Design Tokens：

```text
bg-sc
bg-sc-panel
bg-sc-elevated

border-sc
border-sc-subtle

text-sc
text-sc-secondary
text-sc-muted

text-sc-primary
text-sc-error
text-sc-warning
text-sc-success
```

这样后续 Light Theme / Custom Theme 才容易实现。

---

# 39. Recommended Component Structure

```text
src/
├── app/
│
├── layout/
│   ├── AppShell
│   ├── TopBar
│   ├── ExplorerPanel
│   ├── WorkspacePanel
│   ├── AgentPanel
│   └── StatusBar
│
├── explorer/
│   ├── ProjectExplorer
│   ├── FileTree
│   ├── FileTreeItem
│   └── ArchitectureStats
│
├── workspace/
│   ├── EditorTabs
│   ├── CodeEditor
│   ├── SpecEditor
│   ├── ArchitectureCanvas
│   ├── ArchitectureToolbar
│   └── BottomPanel
│
├── diagnostics/
│   ├── ProblemPanel
│   ├── ProblemTable
│   └── ViolationBadge
│
├── agent/
│   ├── AgentPanel
│   ├── AgentMessage
│   ├── AgentTask
│   ├── ToolExecution
│   ├── CodeDiff
│   ├── ContextChip
│   └── AgentInput
│
└── ui/
    ├── Button
    ├── Input
    ├── Dropdown
    ├── Tabs
    ├── Tooltip
    └── Badge
```

---

# 40. Implementation Priority

不要一次实现所有功能。

推荐按照以下顺序：

### Phase 1 — Shell

```text
TopBar
Explorer
Workspace
Agent
StatusBar
```

先把三栏比例、颜色、间距做准确。

---

### Phase 2 — Explorer

```text
File Tree
Active File
Folder Collapse
Architecture Stats
```

---

### Phase 3 — Workspace

```text
Tabs
Code Editor
Architecture Canvas
Toolbar
```

---

### Phase 4 — Diagnostic

```text
Bottom Panel
Problem Table
Violation Highlight
```

---

### Phase 5 — Agent

```text
Chat
Markdown
Code Block
Diff
Tool Execution
Input
Context
```

---

### Phase 6 — Cross-context Interaction

最终实现：

```text
Explorer
     ↕
Workspace
     ↕
Architecture
     ↕
Diagnostic
     ↕
Agent
```

这一步才是 SpecCode 真正区别于 Cursor / VS Code 的地方。

---

# 41. Final Visual Direction

最终视觉可以概括为：

> **Cursor 的工作区布局 + VS Code 的 IDE 信息密度 + Claude Code 的 Agent 交互 + Codex 的任务执行感 + SpecCode 自身的 Architecture Governance 视觉语言。**

但不要简单复制这些产品。

SpecCode 应保持自己的核心识别：

```text
Dark IDE
    +
Architecture Graph
    +
Specification
    +
Diagnostics
    +
Agent
```

最终用户打开 SpecCode 后，第一视觉感受应该是：

> **“这是一个真正的开发 IDE，只不过它把 Architecture 和 Agent 作为了一等公民。”**

而不是：

> “这是一个带代码编辑器的架构管理 Dashboard。”
