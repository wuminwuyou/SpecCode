//! SpecCode 统一配置（spec-config.yaml）：llm / build / retrieve / vocab 四节。
//!
//! 配置文件位置：SpecCode 仓库根 `spec-config.yaml`（git 跟踪）。发现顺序：
//!   ① 环境变量 `SPEC_CONFIG` → ② cwd 向上搜索 `spec-config.yaml`（≤4 层）→ ③ 内建默认。
//! 词表（vocab）路径相对配置文件所在目录解析；api_key 不落盘（环境变量，见 LlmSection::key_env）。
//!
//! 拆分边界：切分阈值/检索参数/模型端点/词表路径进配置；CONCEPT_MAP/STOP_CHAR/aux 关键词
//! 等查询算法细节留在内核代码（确定性不变式）。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 微模型（OpenAI-compatible Chat Completions）。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct LlmSection {
    pub endpoint: String,
    pub model: String,
    pub max_tokens: u32,
    pub temperature: f64,
    /// api_key 读取的环境变量名（key 不落盘）。
    pub key_env: String,
    /// 并行调用数（建库词表/概述用；GLM-4-flash 最大 20）。
    pub workers: usize,
}

impl Default for LlmSection {
    fn default() -> Self {
        Self {
            endpoint: "https://open.bigmodel.cn/api/paas/v4/chat/completions".to_string(),
            model: "glm-4-flash".to_string(),
            max_tokens: 32000,
            temperature: 0.1,
            key_env: "GLM_API_KEY".to_string(),
            workers: 8,
        }
    }
}

impl LlmSection {
    /// 读取 api_key：key_env（默认 GLM-API-KEY）→ 兼容下划线 GLM_API_KEY → DEEPSEEK_API_KEY。
    pub fn api_key(&self) -> Option<String> {
        std::env::var(&self.key_env)
            .ok()
            .or_else(|| std::env::var("GLM_API_KEY").ok())
            .or_else(|| std::env::var("DEEPSEEK_API_KEY").ok())
    }
}

/// 建库（切分阈值 + 词表 df 阈值）。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct BuildSection {
    pub min_section_level: u8,
    pub chunk_tokens: usize,
    pub core_df_threshold: usize,
}

impl Default for BuildSection {
    fn default() -> Self {
        Self { min_section_level: 2, chunk_tokens: 512, core_df_threshold: 30 }
    }
}

/// v6 检索参数。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct RetrieveSection {
    pub top_k: usize,
    pub w_density: f64,
    pub w_struct: f64,
    pub aux_weight: f64,
    pub diversity_cap: usize,
    pub ext_min_terms: usize,
    /// 拓展桥触发度量："total"（术语+2-gram）| "ctrl"（受控词）。
    pub ext_trigger: String,
    pub w_kw: f64,
    /// 是否启用拓展桥（syn/lower 换词+下位）。
    pub use_ext: bool,
}

impl Default for RetrieveSection {
    fn default() -> Self {
        Self {
            top_k: 10,
            w_density: 0.4,
            w_struct: 0.1,
            aux_weight: 0.3,
            diversity_cap: 2,
            ext_min_terms: 3,
            ext_trigger: "total".to_string(),
            w_kw: 0.0,
            use_ext: false,
        }
    }
}

/// 词表文件路径（**相对规范库目录**——词表是建库产物，跟随规范库走，与 library.db 同级，
/// 用户可打开查看/修改）。由调用方传规范库目录（build out_dir / query library.db 所在目录）解析。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct VocabSection {
    /// 核心词表（129 概念，编目专用，overview/keywords 受控选词，P1）。
    pub core: PathBuf,
    /// 语料术语全集（确定性提取候选直出，每个候选即术语，不聚合；查询术语识别用）。
    pub term_base: PathBuf,
    /// 拓展表·真近义（syn，双向，查询桥）。
    pub extension_syn: PathBuf,
    /// 拓展表·下位（lower，单向上→下，查询桥）。
    pub extension_lower: PathBuf,
}

impl Default for VocabSection {
    fn default() -> Self {
        Self {
            core: PathBuf::from("core_vocab.json"),
            term_base: PathBuf::from("term_base.json"),
            extension_syn: PathBuf::from("extension_syn.json"),
            extension_lower: PathBuf::from("extension_lower.json"),
        }
    }
}

/// 解析后的词表绝对路径（load 时基于 base_dir 解析）。
#[derive(Debug, Clone)]
pub struct VocabPaths {
    pub core: PathBuf,
    pub term_base: PathBuf,
    pub extension_syn: PathBuf,
    pub extension_lower: PathBuf,
}

/// 统一配置。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct SpecConfig {
    /// 建库微模型（规范库内部：词表/概述/语义提炼——任务简单，省 token）。
    pub llm: LlmSection,
    /// Agent 强模型（harness/spec-tui/spec-server 主循环——能力要求高，默认 DeepSeek-v4-flash）。
    pub agent: LlmSection,
    pub build: BuildSection,
    pub retrieve: RetrieveSection,
    pub vocab: VocabSection,
    /// 配置文件所在目录（词表相对解析基准；无文件时 = cwd）。
    #[serde(skip)]
    pub base_dir: PathBuf,
    /// 实际生效的配置文件路径（无文件时 = None）。
    #[serde(skip)]
    pub source: Option<PathBuf>,
}

impl Default for SpecConfig {
    fn default() -> Self {
        Self {
            llm: LlmSection::default(),
            // Agent 强模型（DeepSeek-v4-flash）：默认端点/key 与建库微模型分离
            agent: LlmSection {
                endpoint: "https://api.deepseek.com/v1/chat/completions".to_string(),
                model: "deepseek-v4-flash".to_string(),
                key_env: "DEEPSEEK_API_KEY".to_string(),
                ..LlmSection::default()
            },
            build: BuildSection::default(),
            retrieve: RetrieveSection::default(),
            vocab: VocabSection::default(),
            base_dir: PathBuf::new(),
            source: None,
        }
    }
}

fn abs(base: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base.join(p)
    }
}

impl SpecConfig {
    /// 加载配置：env `SPEC_CONFIG` → cwd 向上搜索 → 内建默认。
    pub fn load() -> anyhow::Result<SpecConfig> {
        if let Some(p) = std::env::var_os("SPEC_CONFIG") {
            return Self::load_from(Path::new(&p));
        }
        let mut dir = std::env::current_dir().unwrap_or_default();
        for _ in 0..4 {
            let cand = dir.join("spec-config.yaml");
            if cand.is_file() {
                return Self::load_from(&cand);
            }
            match dir.parent() {
                Some(p) => dir = p.to_path_buf(),
                None => break,
            }
        }
        let mut sc = SpecConfig::default();
        sc.base_dir = std::env::current_dir().unwrap_or_default();
        Ok(sc)
    }

    /// 从指定配置文件加载。
    pub fn load_from(path: &Path) -> anyhow::Result<SpecConfig> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("读取配置文件 {} 失败: {}", path.display(), e))?;
        let mut sc: SpecConfig = serde_yaml::from_str(&raw)
            .map_err(|e| anyhow::anyhow!("解析配置文件 {} 失败: {}", path.display(), e))?;
        sc.base_dir = path.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
        sc.source = Some(path.to_path_buf());
        Ok(sc)
    }

    /// 词表绝对路径（以规范库目录 `lib_dir` 为基准——词表跟随规范库走）。
    pub fn vocab_paths_for(&self, lib_dir: &Path) -> VocabPaths {
        VocabPaths {
            core: abs(lib_dir, &self.vocab.core),
            term_base: abs(lib_dir, &self.vocab.term_base),
            extension_syn: abs(lib_dir, &self.vocab.extension_syn),
            extension_lower: abs(lib_dir, &self.vocab.extension_lower),
        }
    }

    /// 写默认配置到指定路径（`spec-config init` 用）。
    pub fn write_default(path: &Path) -> anyhow::Result<()> {
        let sc = SpecConfig::default();
        let yaml = serde_yaml::to_string(&sc)
            .map_err(|e| anyhow::anyhow!("序列化默认配置失败: {}", e))?;
        std::fs::write(path, yaml)
            .map_err(|e| anyhow::anyhow!("写入 {} 失败: {}", path.display(), e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_glm_and_v6() {
        let sc = SpecConfig::default();
        assert_eq!(sc.llm.key_env, "GLM_API_KEY");
        assert!(sc.llm.endpoint.contains("bigmodel"));
        assert_eq!(sc.llm.model, "glm-4-flash");
        assert_eq!(sc.build.min_section_level, 2);
        assert_eq!(sc.build.chunk_tokens, 512);
        assert_eq!(sc.build.core_df_threshold, 30);
        assert_eq!(sc.retrieve.w_density, 0.4);
        assert_eq!(sc.retrieve.aux_weight, 0.3);
        assert_eq!(sc.retrieve.ext_min_terms, 3);
        assert_eq!(sc.retrieve.ext_trigger, "total");
    }

    #[test]
    fn vocab_paths_resolve_relative_to_lib_dir() {
        let sc = SpecConfig::default();
        assert_eq!(sc.vocab.core, PathBuf::from("core_vocab.json"), "词表跟随规范库，默认文件名相对规范库目录");
        let vp = sc.vocab_paths_for(Path::new("/spec-lib"));
        assert_eq!(vp.core, PathBuf::from("/spec-lib/core_vocab.json"));
        assert_eq!(vp.term_base, PathBuf::from("/spec-lib/term_base.json"));
        assert_eq!(vp.extension_syn, PathBuf::from("/spec-lib/extension_syn.json"));
        assert_eq!(vp.extension_lower, PathBuf::from("/spec-lib/extension_lower.json"));
    }

    #[test]
    fn write_default_roundtrips_through_load() {
        let dir = std::env::temp_dir().join("spec_config_test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("spec-config.yaml");
        SpecConfig::write_default(&p).unwrap();
        let sc = SpecConfig::load_from(&p).unwrap();
        assert_eq!(sc.llm.key_env, "GLM_API_KEY");
        assert_eq!(sc.build.chunk_tokens, 512);
        assert_eq!(sc.source.as_deref(), Some(p.as_path()));
        std::fs::remove_file(&p).ok();
    }
}
