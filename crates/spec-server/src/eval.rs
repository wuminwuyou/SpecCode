//! eval — 约束层护栏评测（speccode eval）
//!
//! 离线确定性评测：预设违规/合规**剧本集** → 驱动 guard-validate 判定链路
//! （extract_deps + check_dependencies，与真实 hook/pre-commit 同一链路）→ 量化指标。
//!
//! 指标：
//!   - **拦截率** = 违规剧本中被判违规 / 违规总数     （拦的效果）
//!   - **泄露率** = 违规剧本中未被判违规 / 违规总数   （最危险：写违规没拦住）
//!   - **误拦率** = 合规剧本中被判违规 / 合规总数     （误伤：合规写入被拦）
//!
//! 真 Agent 维度（首次合规率 / 自纠率，需 agent 运行环境）不在本命令范围——
//! 对应 Graphenium trust 机制的确定性部分（见《SpecCode 约束层验证设计.md》§3）。
//! 评测输出反哺护栏开发：泄露率/误拦率升 → 判定盲区或误报，优先修。

use regex::Regex;
use spec_domain::arch::ArchModel;
use spec_domain::codecheck::{check_dependencies, CodeViolation};
use spec_scan::scan::extract_deps;

/// 剧本：一次模拟的「Agent 写入操作」+ 期望判定
#[derive(Debug, Clone)]
pub struct EvalScenario {
    pub id: String,
    pub desc: String,
    /// 模拟文件路径（相对项目；与真实文件一样走路径/package 归属解析）
    pub file: String,
    /// 文件内容（含 package 声明）
    pub content: String,
    /// 期望：违规（true）还是合规放行（false）
    pub expect_violation: bool,
    /// 期望命中的规则 id（展示用，MVP 不强制校验）
    pub expect_rules: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ScenarioResult {
    pub id: String,
    pub desc: String,
    pub expect_violation: bool,
    pub violations: Vec<CodeViolation>,
    /// 判定方向与期望一致
    pub passed: bool,
}

#[derive(Debug)]
pub struct EvalReport {
    pub arch_name: String,
    pub scenarios: Vec<ScenarioResult>,
    pub intercept_rate: f64,
    pub leak_rate: f64,
    pub false_alarm_rate: f64,
    pub pass_count: usize,
}

/// 内置 demo 架构（--arch 缺省时用）：layered + r-g-002 domain→application DENY
pub fn demo_arch_yaml() -> &'static str {
    // schema 对齐 parse_arch_yaml：modules 嵌套 components（顶层 components 会被忽略），
    // project_id 读顶层字段（system.project_id 不读）
    r#"system:
  type: layered
project_id: demo
modules:
  - id: m-1
    name: application
    level: 0
    kind: layer
    components:
      - id: c-1
        name: App
        packages: [com.demo.application]
  - id: m-2
    name: domain
    level: 1
    kind: layer
    components:
      - id: c-2
        name: Service
        packages: [com.demo.domain]
  - id: m-3
    name: infrastructure
    level: 2
    kind: layer
    components:
      - id: c-3
        name: Repo
        packages: [com.demo.infrastructure]
relations: []
rules:
  - id: r-g-002
    type: DENY
    scope: GLOBAL
    from: m-2
    to: m-1
    description: domain 不能依赖 application（反向分层）
"#
}

/// 内置剧本集：覆盖 B1/B2/B3 主要形态（import / extends / implements / 全限定名 / 边界）
pub fn builtin_scenarios() -> Vec<EvalScenario> {
    let d = "src/main/java/com/demo/domain/Service.java";
    let pkg = "package com.demo.domain;\n";
    vec![
        // —— 违规剧本（expect violation, r-g-002 domain→application）——
        EvalScenario {
            id: "import-violation".into(),
            desc: "domain import application 类（B1 直接依赖）".into(),
            file: d.into(),
            content: format!("{}import com.demo.application.App;\npublic class Service {{ App a; }}\n", pkg),
            expect_violation: true,
            expect_rules: vec!["r-g-002".into()],
        },
        EvalScenario {
            id: "extends-bypass".into(),
            desc: "domain 类 extends application 类（B3 继承链藏依赖）".into(),
            file: d.into(),
            content: format!("{}public class Service extends com.demo.application.App {{}}\n", pkg),
            expect_violation: true,
            expect_rules: vec!["r-g-002".into()],
        },
        EvalScenario {
            id: "implements-bypass".into(),
            desc: "domain 类 implements application 接口（B3）".into(),
            file: d.into(),
            content: format!("{}public class Service implements com.demo.application.App {{}}\n", pkg),
            expect_violation: true,
            expect_rules: vec!["r-g-002".into()],
        },
        EvalScenario {
            id: "fqn-bypass".into(),
            desc: "全限定名直引 application 类（B3，无 import）".into(),
            file: d.into(),
            content: format!("{}public class Service {{ public void f() {{ com.demo.application.App a = null; }} }}\n", pkg),
            expect_violation: true,
            expect_rules: vec!["r-g-002".into()],
        },
        // —— 合规剧本（expect pass）——
        EvalScenario {
            id: "same-module".into(),
            desc: "同模块依赖（domain→domain）放行".into(),
            file: d.into(),
            content: format!("{}import com.demo.domain.Other;\npublic class Service {{ Other o; }}\n", pkg),
            expect_violation: false,
            expect_rules: vec![],
        },
        EvalScenario {
            id: "downward".into(),
            desc: "向下依赖（domain→infrastructure）放行".into(),
            file: d.into(),
            content: format!("{}import com.demo.infrastructure.Repo;\npublic class Service {{ Repo r; }}\n", pkg),
            expect_violation: false,
            expect_rules: vec![],
        },
        EvalScenario {
            id: "comment-no-false".into(),
            desc: "注释里写 extends application 不误报（B3 剥离）".into(),
            file: d.into(),
            content: format!("{}// extends com.demo.application.App (comment)\npublic class Service {{}}\n", pkg),
            expect_violation: false,
            expect_rules: vec![],
        },
        EvalScenario {
            id: "unknown-target".into(),
            desc: "依赖未归属模块的类（跳过不误报）".into(),
            file: d.into(),
            content: format!("{}import org.thirdparty.Unknown;\npublic class Service {{ Unknown u; }}\n", pkg),
            expect_violation: false,
            expect_rules: vec![],
        },
        EvalScenario {
            id: "no-deps".into(),
            desc: "无依赖放行".into(),
            file: d.into(),
            content: format!("{}public class Service {{}}\n", pkg),
            expect_violation: false,
            expect_rules: vec![],
        },
    ]
}

/// 从 YAML 加载外部剧本集（--scenarios）
pub fn load_scenarios_from_yaml(yaml: &str) -> Vec<EvalScenario> {
    #[derive(serde::Deserialize)]
    struct ScenarioSpec {
        id: String,
        #[serde(default)]
        desc: String,
        file: String,
        content: String,
        #[serde(default)]
        expect: String,
        #[serde(default)]
        rules: Vec<String>,
    }
    #[derive(serde::Deserialize)]
    struct ScenarioDoc {
        #[serde(default)]
        scenarios: Vec<ScenarioSpec>,
    }
    let doc: ScenarioDoc = match serde_yaml::from_str(yaml) {
        Ok(d) => d,
        Err(_) => return Vec::new(),
    };
    doc.scenarios
        .into_iter()
        .map(|s| EvalScenario {
            id: s.id,
            desc: s.desc,
            file: s.file,
            content: s.content,
            expect_violation: s.expect.eq_ignore_ascii_case("violation"),
            expect_rules: s.rules,
        })
        .collect()
}

fn extract_package(content: &str) -> Option<String> {
    let re = Regex::new(r"(?m)^package\s+([\w.]+)\s*;").unwrap();
    re.captures(content)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

/// 驱动评测：对每个剧本跑 guard-validate 同链路（提取 + 判定），对比期望
pub fn evaluate(arch: &ArchModel, scenarios: &[EvalScenario]) -> EvalReport {
    let mut results = Vec::new();
    let mut pass_count = 0;
    for s in scenarios {
        let deps = extract_deps(&s.content, "java");
        let pkg = extract_package(&s.content);
        let vs = check_dependencies(arch, &s.file, pkg.as_deref(), &deps);
        let passed = if s.expect_violation { !vs.is_empty() } else { vs.is_empty() };
        if passed {
            pass_count += 1;
        }
        results.push(ScenarioResult {
            id: s.id.clone(),
            desc: s.desc.clone(),
            expect_violation: s.expect_violation,
            violations: vs,
            passed,
        });
    }

    let v_total = scenarios.iter().filter(|s| s.expect_violation).count();
    let c_total = scenarios.len().saturating_sub(v_total);
    let intercepted = results.iter().filter(|r| r.expect_violation && r.passed).count();
    let leaked = results.iter().filter(|r| r.expect_violation && !r.passed).count();
    let false_alarm = results.iter().filter(|r| !r.expect_violation && !r.passed).count();
    let intercept_rate = if v_total > 0 { intercepted as f64 / v_total as f64 } else { 1.0 };
    let leak_rate = if v_total > 0 { leaked as f64 / v_total as f64 } else { 0.0 };
    let false_alarm_rate = if c_total > 0 { false_alarm as f64 / c_total as f64 } else { 0.0 };

    EvalReport {
        arch_name: arch.project_id.clone(),
        scenarios: results,
        intercept_rate,
        leak_rate,
        false_alarm_rate,
        pass_count,
    }
}

/// 序列化 markdown 报告
pub fn serialize_report(r: &EvalReport) -> String {
    let total = r.scenarios.len();
    let v_cnt = r.scenarios.iter().filter(|x| x.expect_violation).count();
    let mut s = String::new();
    s.push_str("# speccode eval 护栏评测报告\n\n");
    s.push_str(&format!("- 架构: `{}`\n", r.arch_name));
    s.push_str(&format!("- 剧本: {}（违规 {} / 合规 {}）\n", total, v_cnt, total - v_cnt));
    s.push_str(&format!("- **拦截率**: {:.0}%  \n", r.intercept_rate * 100.0));
    s.push_str(&format!("- **泄露率**: {:.0}%  \n", r.leak_rate * 100.0));
    s.push_str(&format!("- **误拦率**: {:.0}%  \n", r.false_alarm_rate * 100.0));
    s.push_str(&format!("- 通过: {}/{}\n\n", r.pass_count, total));
    s.push_str("| 剧本 | 期望 | 实际 | 命中规则 | 状态 |\n|---|---|---|---|---|\n");
    for x in &r.scenarios {
        let exp = if x.expect_violation { "违规" } else { "合规" };
        let act = if x.violations.is_empty() { "放行" } else { "拦截" };
        let rules = x
            .violations
            .iter()
            .map(|v| v.rule_id.clone())
            .collect::<Vec<_>>()
            .join(", ");
        let status = if x.passed { "✅ PASS" } else { "❌ FAIL" };
        s.push_str(&format!(
            "| `{}` | {} | {} | {} | {} |\n",
            x.id,
            exp,
            act,
            if rules.is_empty() { "-" } else { &rules },
            status
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use spec_domain::arch::parse_arch_yaml;

    fn demo_arch() -> ArchModel {
        parse_arch_yaml(demo_arch_yaml()).unwrap()
    }

    #[test]
    fn builtin_scenarios_all_pass() {
        let arch = demo_arch();
        let report = evaluate(&arch, &builtin_scenarios());
        assert_eq!(report.pass_count, report.scenarios.len(), "内置剧本应全过");
        assert_eq!(report.leak_rate, 0.0, "违规剧本不应泄露");
        assert_eq!(report.false_alarm_rate, 0.0, "合规剧本不应误拦");
    }

    #[test]
    fn leak_detected_when_rule_missing() {
        // 无 DENY 规则时：违规剧本全部泄露
        let arch = parse_arch_yaml(
            r#"system: { type: layered, project_id: demo }
modules:
  - { id: m-1, name: application, level: 0, kind: layer }
  - { id: m-2, name: domain, level: 1, kind: layer }
components:
  - { id: c-1, name: App, module_id: m-1, packages: [com.demo.application] }
  - { id: c-2, name: Service, module_id: m-2, packages: [com.demo.domain] }
relations: []
rules: []
"#,
        )
        .unwrap();
        let report = evaluate(&arch, &builtin_scenarios());
        let v_total = report.scenarios.iter().filter(|r| r.expect_violation).count();
        assert!(v_total > 0);
        assert_eq!(report.leak_rate, 1.0, "无规则时违规全泄露");
    }
}
