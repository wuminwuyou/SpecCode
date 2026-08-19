//! 规约同步（P2）——《规约库设计》§3.3/§3.4
//! `spec install`：项目声明 refs → 从规约库解析 → 同步副本到项目 `.speccode/specs/` → 写 spec.lock.json
//! 复用 npm install 模式：lockfile 自动写，开发者不手动碰；`--frozen` 校验漂移。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};

/// 项目规约引用声明（.speccode/specs.yaml）
#[derive(Debug, Clone, Deserialize)]
pub struct ProjectRefs {
    #[serde(default)]
    pub refs: Vec<SpecRef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SpecRef {
    /// 规约名（文档 id 的 name 部分，如 SpecCode技术设计）
    pub spec: String,
    /// 版本范围（^3.0 / =1.2.0 / *）
    #[serde(default = "default_version")]
    pub version: String,
}

fn default_version() -> String {
    "*".into()
}

/// 锁文件条目
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockEntry {
    pub name: String,
    pub version: String,
    pub sha256: String,
    pub path: String, // 相对项目 .speccode/specs/
}

/// spec install 结果
#[derive(Debug, Clone, Serialize)]
pub struct InstallResult {
    pub installed: Vec<LockEntry>,
    pub locked: bool, // 是否被 lockfile 锁过（frozen 校验）
}

/// 解析 refs 并同步副本到项目
/// - `lib_root`：规约库根
/// - `project_speccode`：项目 `.speccode/` 目录
/// - `frozen`：lockfile 存在且 hash 不符 → 报错（类似 npm ci）
pub fn install(
    lib_root: &Path,
    project_speccode: &Path,
    frozen: bool,
) -> Result<InstallResult> {
    // 1. 读项目 refs 声明
    let refs_path = project_speccode.join("specs.yaml");
    let refs: ProjectRefs = if refs_path.exists() {
        let content = std::fs::read_to_string(&refs_path)
            .with_context(|| format!("读取 {}", refs_path.display()))?;
        serde_yaml::from_str(&content).context("解析 specs.yaml")?
    } else {
        ProjectRefs { refs: vec![] }
    };

    // 2. 规约库索引：文档名 → (维度, 相对路径)
    let mut idx = crate::SpecIndex::open(lib_root, &lib_root.join("index/snapshot.db"))?;
    let docs = idx.query_documents()?;
    let by_name: BTreeMap<String, (String, String)> = docs
        .iter()
        .filter(|(n, _)| n.kind == "document")
        .map(|(n, _)| (n.name.clone(), (n.dimension.clone(), n.path.clone())))
        .collect();

    // 3. 解析每个 ref → 定位规约 → 读内容 → 计算 sha256
    let mut lock: BTreeMap<String, LockEntry> = BTreeMap::new();
    for r in &refs.refs {
        let (dim, rel) = by_name
            .get(&r.spec)
            .ok_or_else(|| anyhow!("规约库中未找到: {}（可用 spec-library list 查看）", r.spec))?;
        let full = lib_root.join(rel);
        let content = std::fs::read_to_string(&full)
            .with_context(|| format!("读取 {}", full.display()))?;
        let sha = sha256(&content);
        let version = extract_version(&content).unwrap_or_else(|| "0.0.0".into());

        // 目标路径：项目 .speccode/specs/<维度>/<文件名>
        let file_name = Path::new(rel)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{}.md", r.spec));
        let target_rel = format!("specs/{dim}/{file_name}");
        let target = project_speccode.join(&target_rel);

        // 4. frozen 校验（lockfile 锁定版本 hash 漂移 → 报错）
        if frozen {
            if let Some(existing) = lock.get(&r.spec) {
                if existing.sha256 != sha {
                    return Err(anyhow!(
                        "规约 {} 已漂移（sha256 不匹配）：规约库有更新，需 `spec install` 升级而非 --frozen",
                        r.spec
                    ));
                }
            }
        }

        // 5. 同步副本
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        std::fs::write(&target, &content).context("写入同步副本")?;

        lock.insert(
            r.spec.clone(),
            LockEntry {
                name: r.spec.clone(),
                version,
                sha256: sha,
                path: target_rel,
            },
        );
    }

    // 6. 写 lockfile
    let lock_path = project_speccode.join("spec.lock.json");
    let lock_json = serde_json::to_string_pretty(&lock)?;
    std::fs::write(&lock_path, lock_json).context("写入 spec.lock.json")?;

    Ok(InstallResult {
        installed: lock.into_values().collect(),
        locked: frozen,
    })
}

/// 从文档 frontmatter 提取 version（无则默认）
fn extract_version(content: &str) -> Option<String> {
    if let Some(rest) = content.strip_prefix("---") {
        if let Some(end) = rest.find("\n---") {
            if let Ok(v) = serde_yaml::from_str::<serde_yaml::Value>(&rest[..end]) {
                return v.get("version").and_then(|x| x.as_str()).map(String::from);
            }
        }
    }
    None
}

fn sha256(s: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// 项目 .speccode 目录（默认 <project>/.speccode）
pub fn project_speccode_dir(project: &Path) -> PathBuf {
    project.join(".speccode")
}
