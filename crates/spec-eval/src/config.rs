//! 评估项目配置（5 个 DS 基准项目）

/// 相对 ArchitectPilot 根的 test 目录
pub const TEST_DIR: &str = "test";
/// Bunch 编译产物目录（class 根，含 bunch/ 包结构）
pub const BUNCH_OUT: &str = "开源项目参考/Bunch-master/out";
/// Bunch driver 目录（RunBunch.class）
pub const BUNCH_DRIVER: &str = "开源项目参考/Bunch-master/driver";

#[derive(Debug, Clone)]
pub struct ProjectConfig {
    /// 短名（CLI 用）
    pub name: &'static str,
    /// 相对 test/ 的目录
    pub dir: &'static str,
    /// 源码根（相对项目根）
    pub roots: Vec<&'static str>,
    /// 排除前缀（相对项目根，如 java/jakarta）
    pub excludes: Vec<&'static str>,
    /// 架构风格说明
    pub note: &'static str,
}

pub fn projects() -> Vec<ProjectConfig> {
    vec![
        ProjectConfig {
            name: "unibridge",
            dir: "UnibridgeBackend",
            roots: vec!["src/main/java"],
            excludes: vec![],
            note: "DDD 分层单体（265 java）",
        },
        ProjectConfig {
            name: "petclinic",
            dir: "spring-petclinic-main",
            roots: vec!["src/main/java"],
            excludes: vec![],
            note: "三层单体（49 java）",
        },
        ProjectConfig {
            name: "tomcat",
            dir: "tomcat-main",
            roots: vec!["java"],
            excludes: vec!["java/jakarta"],
            note: "插件化模块化（java/org，排除 jakarta 兼容层）",
        },
        ProjectConfig {
            name: "jhipster",
            dir: "jhipster-sample-app-main",
            roots: vec!["src/main/java", "src/main/webapp/app"],
            excludes: vec![],
            note: "DDD/微服务风格 Spring Boot + Angular 前端（136 java + 277 ts）",
        },
        ProjectConfig {
            name: "microservices",
            dir: "microservices-demo-main",
            roots: vec!["src"],
            excludes: vec![],
            note: "多语言微服务（按服务=模块，类粒度不适用）",
        },
    ]
}

pub fn find_project(name: &str) -> Option<ProjectConfig> {
    projects().into_iter().find(|p| p.name == name)
}
