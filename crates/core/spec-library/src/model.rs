//! 规范库模型：Entry（条目）+ Ref（跨文档引用）。
//! 对应建库方案 §2 阶段①（壳解析）的确定性数据结构。

/// 跨文档引用（§2.4）：文档级 / 章节级（锚点式、序号提示式）。
#[derive(Debug, Clone)]
pub struct Ref {
    pub doc: String,                 // 目标文档名
    pub granularity: Granularity,    // Doc | Section
    pub anchor: Option<String>,      // 章节级·锚点式：目标章节 slug
    pub number: Option<String>,      // 章节级·序号提示式："3.1"
    pub hint: Option<String>,        // 章节级·序号提示式："K8s资源限制"
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Granularity {
    Doc,
    Section,
}

/// 隐式引用候选（微模型产出，过③证据闸后成隐式 references 边，§5.4）。
#[derive(Debug, Clone)]
pub struct ImplicitRef {
    pub target: String,     // 关联概念/主题
    pub evidence: String,   // body 逐字引用（证据闸校验子串）
    pub confidence: f64,    // 0.0-1.0
}

/// 规约条目（壳：可判定/检索的结构化单元）。
#[derive(Debug, Clone)]
pub struct Entry {
    pub id: String,
    pub kind: &'static str,          // "document" | "section"
    pub name: String,
    pub path: String,
    pub dimension: Option<String>,
    pub summary: String,
    pub body: String,
    pub refs: Vec<Ref>,              // 仅文档条目持有（extract_refs 于文档级）
    pub strength: Option<String>,
    pub priority: Option<String>,
    pub keywords: String,
    pub overview: Option<String>,    // L1 概述（brief/key_points/when_to_use JSON，微模型产物，P0）
    pub dimension_soft: Option<String>, // 模型维度建议（软信号，不直接进打分，§3.3）
    pub implicit_refs: Vec<ImplicitRef>, // 隐式引用候选（evidence 证据闸，§3.4/§5.4）
    pub parent: Option<String>,
    pub confidence: f64,
    pub classified_by: String,
    pub line: usize,
    // 关联性1（§2.1.1，切分结构性副产品）
    pub level: u8,
    pub prev: Option<String>,
    pub next: Option<String>,
    pub parent_shell: Option<String>,
    pub prev_shell: Option<String>,
    pub next_shell: Option<String>,
    pub anchor: Option<String>,
    pub children: Vec<Entry>,        // 同父兄弟（文档序，解析期中间结构）
}

impl Entry {
    pub fn new_document(id: String, name: String, path: String, summary: String) -> Self {
        Entry {
            id,
            kind: "document",
            name,
            path,
            dimension: None,
            summary,
            body: String::new(),
            refs: Vec::new(),
            strength: None,
            priority: None,
            keywords: String::new(),
            overview: None,
            dimension_soft: None,
            implicit_refs: Vec::new(),
            parent: None,
            confidence: 0.0,
            classified_by: "deterministic".into(),
            line: 1,
            level: 1,
            prev: None,
            next: None,
            parent_shell: None,
            prev_shell: None,
            next_shell: None,
            anchor: None,
            children: Vec::new(),
        }
    }

    pub fn new_section(
        id: String,
        name: String,
        path: String,
        parent: String,
        line: usize,
        level: u8,
        anchor: String,
    ) -> Self {
        Entry {
            id,
            kind: "section",
            name,
            path,
            dimension: None,
            summary: String::new(),
            body: String::new(),
            refs: Vec::new(),
            strength: None,
            priority: None,
            keywords: String::new(),
            overview: None,
            dimension_soft: None,
            implicit_refs: Vec::new(),
            parent: Some(parent),
            confidence: 0.0,
            classified_by: "deterministic".into(),
            line,
            level,
            prev: None,
            next: None,
            parent_shell: None,
            prev_shell: None,
            next_shell: None,
            anchor: Some(anchor),
            children: Vec::new(),
        }
    }
}
