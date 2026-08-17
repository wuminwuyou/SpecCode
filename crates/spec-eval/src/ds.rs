//! DS 基准解析器
//!
//! 解析 `<项目>/.SpecCode/.architecture/architecture-ds.yaml`，
//! 用扫描对象全集展开 components[].packages[] 条目
//! （类全名精确 / 包前缀 / 目录前缀），得到：
//!   - L3 组件分区：对象 → 组件
//!   - L2 模块分区：对象 → 模块
//!
//! 对象标识与 scan.rs 一致：Java=类全名，其他=相对项目根路径。

use std::collections::HashMap;

use anyhow::{anyhow, Result};
use serde::Deserialize;

use spec_scan::scan::ScanResult;

#[derive(Debug, Deserialize)]
pub struct DsFile {
    #[serde(rename = "projectId")]
    pub project_id: Option<String>,
    pub system: Option<System>,
    pub modules: Vec<DsModule>,
}

#[derive(Debug, Deserialize)]
pub struct System {
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub sys_type: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DsModule {
    pub id: String,
    pub name: String,
    pub level: Option<i64>,
    pub components: Vec<DsComponent>,
}

#[derive(Debug, Deserialize)]
pub struct DsComponent {
    pub id: String,
    pub name: String,
    pub packages: Vec<String>,
}

/// 展开结果：对象 id 列表（保序，先去重）
pub struct DsResult {
    /// 展开后的对象（扫描对象 id）
    pub objects: Vec<String>,
    /// 对象 → 组件簇号
    pub comp_partition: HashMap<String, usize>,
    /// 对象 → 模块簇号
    pub mod_partition: HashMap<String, usize>,
    /// 簇号 → 组件名
    pub comp_names: HashMap<usize, String>,
    /// 簇号 → 模块名
    pub mod_names: HashMap<usize, String>,
    pub module_count: usize,
    pub component_count: usize,
    /// 未解析条目 (entry, 所属组件/模块)
    pub unresolved: Vec<(String, String)>,
    /// 扫描对象总数（覆盖率分母）
    pub scan_object_count: usize,
}

impl DsResult {
    /// DS 覆盖率：展开对象数 / 扫描对象数
    pub fn coverage(&self) -> f64 {
        if self.scan_object_count == 0 {
            return 0.0;
        }
        self.objects.len() as f64 / self.scan_object_count as f64
    }
}

/// 展开单个 packages 条目：精确匹配或前缀匹配（包前缀 `.` / 目录前缀 `/`）
fn expand_entry(entry: &str, index: &HashMap<String, usize>) -> Vec<String> {
    if index.contains_key(entry) {
        return vec![entry.to_string()];
    }
    let dot_prefix = format!("{}.", entry);
    let slash_prefix = format!("{}/", entry);
    let mut out = Vec::new();
    for id in index.keys() {
        if id.starts_with(&dot_prefix) || id.starts_with(&slash_prefix) {
            out.push(id.clone());
        }
    }
    out
}

/// 解析 DS 文件
pub fn parse_ds(ds_path: &str, scan: &ScanResult) -> Result<DsResult> {
    let text = std::fs::read_to_string(ds_path)
        .map_err(|e| anyhow!("读取 DS 失败 {}: {}", ds_path, e))?;
    let ds: DsFile = serde_yaml::from_str(&text)
        .map_err(|e| anyhow!("解析 DS YAML 失败 {}: {}", ds_path, e))?;

    let mut comp_partition: HashMap<String, usize> = HashMap::new();
    let mut mod_partition: HashMap<String, usize> = HashMap::new();
    let mut comp_names: HashMap<usize, String> = HashMap::new();
    let mut mod_names: HashMap<usize, String> = HashMap::new();
    let mut objects: Vec<String> = Vec::new();
    let mut unresolved: Vec<(String, String)> = Vec::new();

    let mut mod_cluster = 0usize;
    for m in &ds.modules {
        mod_names.insert(mod_cluster, m.name.clone());
        for c in &m.components {
            let comp_cluster = comp_names.len();
            comp_names.insert(comp_cluster, c.name.clone());
            for entry in &c.packages {
                let matched = expand_entry(entry, &scan.index);
                if matched.is_empty() {
                    unresolved.push((entry.clone(), c.id.clone()));
                    continue;
                }
                for obj in matched {
                    if !comp_partition.contains_key(&obj) {
                        comp_partition.insert(obj.clone(), comp_cluster);
                        mod_partition.insert(obj.clone(), mod_cluster);
                        objects.push(obj);
                    }
                }
            }
        }
        mod_cluster += 1;
    }

    let module_count = mod_cluster;
    let component_count = comp_names.len();

    Ok(DsResult {
        objects,
        comp_partition,
        mod_partition,
        comp_names,
        mod_names,
        module_count,
        component_count,
        unresolved,
        scan_object_count: scan.objects.len(),
    })
}
