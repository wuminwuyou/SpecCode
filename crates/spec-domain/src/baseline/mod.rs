//! 基线（Baseline）— Git 边界增量判定
//!
//! 基线以 Git 为边界：首次建基线快照已知违规（存量技术债，CI/PR 不阻断），
//! 之后按唯一键 (ruleId + from + to) 区分新增（拦截）/ 已知（展示）；rebase 更新基线逐步收敛。
//! 对应技术设计 3.3 基线存储。

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::rule_engine::{Violation, ViolationLevel};

/// 基线存储路径（相对架构目录：<项目>/.SpecCode/.architecture/baselines/）
pub const BASELINE_DIR: &str = ".SpecCode/.architecture/baselines";

/// 变更事件（时序统一：事件日志，delta 语义）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineEvent {
    /// ADDED（新增违规）/ REMOVED（已修复移除）
    pub action: String,
    /// 违规唯一键（ruleId|fingerprint|from|to）
    pub key: String,
    /// 发生时间标记（rebase 的 commit）
    pub at: String,
}

/// 基线快照（JSON 文件）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Baseline {
    pub project_id: String,
    /// 基线 commit id（Git 边界）；非 git 仓库为 "no-git"
    pub commit: String,
    /// 已知违规唯一键集合（ruleId|from|to）
    pub known_violations: Vec<String>,
    /// 变更事件日志（时序统一：存量消化的审计轨迹）
    #[serde(default)]
    pub events: Vec<BaselineEvent>,
}

impl Baseline {
    /// 由当前违规集合构建基线（键去重排序）
    pub fn build(violations: &[Violation], project_id: &str, commit: &str) -> Baseline {
        let mut keys: Vec<String> = violations.iter().map(Violation::key).collect();
        keys.sort();
        keys.dedup();
        Baseline {
            project_id: project_id.to_string(),
            commit: commit.to_string(),
            known_violations: keys,
            events: Vec::new(),
        }
    }

    /// 旧基线 → 新键集合的变更事件（ADDED 新增 / REMOVED 修复移除）
    pub fn diff_events(&self, new_keys: &[String], at: &str) -> Vec<BaselineEvent> {
        let old: HashSet<&str> = self.known_violations.iter().map(|s| s.as_str()).collect();
        let new: HashSet<&str> = new_keys.iter().map(|s| s.as_str()).collect();
        let mut events = Vec::new();
        for k in &new {
            if !old.contains(k) {
                events.push(BaselineEvent {
                    action: "ADDED".to_string(),
                    key: k.to_string(),
                    at: at.to_string(),
                });
            }
        }
        for k in &old {
            if !new.contains(k) {
                events.push(BaselineEvent {
                    action: "REMOVED".to_string(),
                    key: k.to_string(),
                    at: at.to_string(),
                });
            }
        }
        events
    }

    /// 保存到 JSON（自动建目录）
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    /// 读取；文件不存在返回 Ok(None)
    pub fn load(path: &Path) -> anyhow::Result<Option<Baseline>> {
        match std::fs::read_to_string(path) {
            Ok(s) => Ok(Some(serde_json::from_str(&s)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// 当前违规 → (新增, 存量)：唯一键 ruleId|from|to 命中 known → Known，否则 New
    pub fn diff(&self, current: &[Violation]) -> (Vec<Violation>, Vec<Violation>) {
        let known: HashSet<&str> = self.known_violations.iter().map(|s| s.as_str()).collect();
        let mut new = Vec::new();
        let mut known_v = Vec::new();
        for mut v in current.iter().cloned() {
            if known.contains(v.key().as_str()) {
                v.level = ViolationLevel::Known;
                known_v.push(v);
            } else {
                v.level = ViolationLevel::New;
                new.push(v);
            }
        }
        (new, known_v)
    }

    /// 基线中当前已消失的违规数（存量逐步消化 → 已修复）
    pub fn resolved_count(&self, current: &[Violation]) -> usize {
        let current_keys: HashSet<String> = current.iter().map(Violation::key).collect();
        self.known_violations
            .iter()
            .filter(|k| !current_keys.contains(*k))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_events_produces_added_and_removed() {
        let old = Baseline {
            project_id: "demo".into(),
            commit: "c1".into(),
            known_violations: vec!["r1|k|a|b".into(), "r2|k|c|d".into()],
            events: vec![],
        };
        // 新集合：r1 保留、r2 移除、r3 新增
        let new_keys = vec!["r1|k|a|b".to_string(), "r3|k|e|f".to_string()];
        let events = old.diff_events(&new_keys, "c2");
        let added: Vec<_> = events.iter().filter(|e| e.action == "ADDED").collect();
        let removed: Vec<_> = events.iter().filter(|e| e.action == "REMOVED").collect();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0].key, "r3|k|e|f");
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].key, "r2|k|c|d");
        assert!(events.iter().all(|e| e.at == "c2"));
    }
}
