//! 六维维度分类（确定性打分器，对应建库方案 §2 阶段③ D1）。
//! 信号：文件名精确命中（压倒性）> 文件名模糊(3) > 标题/名(2) > 正文前 2000 字(1)。
//! 平局按 DIM_PRIORITY 打破（确定性）；章节继承所属文档维度。

use crate::model::Entry;
use regex::Regex;
use std::collections::HashMap;

pub const DIMENSIONS: [&str; 6] = [
    "architecture", "operations", "product", "quality", "engineering", "nonfunctional",
];

pub const DIM_TERMS: &[(&str, &[&str])] = &[
    ("architecture", &["架构", "分层", "模块", "组件", "依赖", "边界", "内核", "接口", "隔离", "聚合", "微服务", "逆向", "architecture", "module", "layer", "依赖方向"]),
    ("operations", &["运维", "部署", "k8s", "kubernetes", "jvm", "配置", "超时", "重试", "日志", "监控", "告警", "发布", "回滚", "环境", "命令行", "cli", "用例"]),
    ("product", &["prd", "产品", "需求", "用户故事", "feature", "验收", "目标", "用户", "story", "竞品", "定位", "界面", "交互"]),
    ("quality", &["质量", "测试", "验证", "场景", "安全", "评估", "审查", "用例", "违规", "审计", "误报", "召回", "漏报", "gwt"]),
    ("engineering", &["工程", "技术", "设计", "实现", "算法", "开发", "rust", "代码", "规范", "技术栈", "脚手架", "内核", "约束层", "规约库", "spec", "hook", "引擎", "重构", "迁移", "双外壳", "工作架构"]),
    ("nonfunctional", &["非功能", "性能", "可维护", "可扩展", "延迟", "p99", "吞吐", "容量", "可靠性", "可用性", "可观测"]),
];

const FILENAME_HINTS: &[(&str, &[&str])] = &[
    ("product", &["prd"]),
    ("operations", &["使用文档", "cli"]),
    ("engineering", &["技术设计", "算法", "开发", "规范", "实现", "审查", "分析", "评估", "迁移"]),
    ("quality", &["验证", "测试", "视觉"]),
    ("architecture", &["架构"]),
];

// 文件名 → 目标维度（精确命中，最高权重；归一化文件名键）
const FILENAME_EXACT: &[(&str, &str)] = &[
    ("speccode设计prd", "product"),
    ("speccode技术设计", "engineering"),
    ("speccode约束层设计与开发", "engineering"),
    ("speccode约束层验证设计", "quality"),
    ("speccode规约库设计", "engineering"),
    ("speccode规约库开发日志", "engineering"),
    ("speccode工作架构", "architecture"),
    ("speccodecli使用文档", "operations"),
    ("speccode两类规约处理分析", "engineering"),
    ("speccode架构恢复算法开发", "engineering"),
    ("speccode架构恢复算法改进", "engineering"),
    ("speccode架构恢复算法改进审查", "engineering"),
    ("架构恢复规范与算法指导", "engineering"),
    ("speccode前端视觉设计稿", "quality"),
    ("speccodeagent开发文档", "engineering"),
    ("speccode约束层开发日志", "engineering"),
    ("speccodepi迁移评估", "engineering"),
    ("speccodem3可视化前端开发", "engineering"),
    ("架构图可视化实现文档", "engineering"),
];

// 平局 tie-break 优先级（替代字母序）：工程类优先。
const DIM_PRIORITY: [&str; 6] = ["engineering", "product", "architecture", "operations", "quality", "nonfunctional"];

fn norm(name: &str) -> String {
    let re = Regex::new(r"[^0-9a-zA-Z\u{4e00}-\u{9fff}\u{3400}-\u{4dbf}]").unwrap();
    re.replace_all(name, "").to_string().to_ascii_lowercase()
}

fn filename_stem(path: &str) -> String {
    let base = path
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_string();
    let stem = base
        .strip_suffix(".md")
        .or_else(|| base.strip_suffix(".MD"))
        .unwrap_or(&base);
    norm(stem)
}

/// 文档级打分 → (dimension, confidence)。
pub fn classify_document(entry: &Entry) -> (Option<String>, f64) {
    let fname = filename_stem(&entry.path);
    if let Some((_, dim)) = FILENAME_EXACT.iter().find(|(k, _)| *k == fname) {
        return (Some(dim.to_string()), 1.0);
    }

    let mut scores: HashMap<&str, f64> = HashMap::new();
    for (dim, _) in DIMENSIONS.iter().enumerate() {
        scores.insert(DIMENSIONS[dim], 0.0);
    }
    for (dim, hints) in FILENAME_HINTS {
        for h in *hints {
            if fname.contains(h) {
                *scores.get_mut(dim).unwrap() += 3.0;
            }
        }
    }
    for (dim, terms) in DIM_TERMS {
        for t in *terms {
            if entry.name.contains(t) {
                *scores.get_mut(dim).unwrap() += 2.0;
            }
        }
    }
    let sample: String = format!("{}\n{}", entry.summary, entry.body).chars().take(2000).collect();
    for (dim, terms) in DIM_TERMS {
        for t in *terms {
            if sample.contains(t) {
                *scores.get_mut(dim).unwrap() += 1.0;
            }
        }
    }

    let mut ranked: Vec<(&str, f64)> = scores.into_iter().collect();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1).unwrap()
            .then_with(|| {
                DIM_PRIORITY
                    .iter()
                    .position(|d| *d == a.0)
                    .unwrap()
                    .cmp(&DIM_PRIORITY.iter().position(|d| *d == b.0).unwrap())
            })
    });
    let (best_dim, best) = ranked[0];
    let second = if ranked.len() > 1 { ranked[1].1 } else { 0.0 };
    let confidence = if best > 0.0 { (best - second) / best } else { 0.0 };
    let dimension = if best > 0.0 { Some(best_dim.to_string()) } else { None };
    (dimension, confidence)
}

/// 文档级分类；章节继承所属文档维度（沿 :s 前缀归属）。
pub fn classify_all(docs: &mut [Entry], sections: &mut [Entry]) {
    for doc in docs.iter_mut() {
        let (dim, conf) = classify_document(doc);
        doc.dimension = dim;
        doc.confidence = conf;
    }
    let dim_map: HashMap<&str, (&str, f64)> = docs
        .iter()
        .filter_map(|d| d.dimension.as_ref().map(|dim| (d.id.as_str(), (dim.as_str(), d.confidence))))
        .collect();
    for sec in sections.iter_mut() {
        let doc_id = doc_of(&sec.id);
        if let Some((dim, conf)) = dim_map.get(doc_id.as_str()) {
            sec.dimension = Some(dim.to_string());
            sec.confidence = *conf;
        }
    }
}

/// 条目 id → 所属文档 id（section `doc:x:sN` → `doc:x`；文档 id 原样）。
pub fn doc_of(entry_id: &str) -> String {
    if let Some(i) = entry_id.find(":s") {
        entry_id[..i].to_string()
    } else {
        entry_id.to_string()
    }
}

/// 维度软信号比对（§3.3：打分器权威，模型 dimension 建议作软信号——分歧计数供 report/审计，
/// 不直接改变打分器维度）。
pub fn dimension_divergence(docs: &[Entry], sections: &[Entry]) -> usize {
    let mut div = 0usize;
    for e in docs.iter().chain(sections.iter()) {
        if let Some(soft) = &e.dimension_soft {
            if e.dimension.as_deref() != Some(soft.as_str()) {
                div += 1;
            }
        }
    }
    div
}
