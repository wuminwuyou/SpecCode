//! Bunch 官方算法驱动（Java subprocess）
//!
//! 写 MDG 文件 → 调 `RunBunch.java`（Bunch-master/driver）→ 解析簇输出。
//! MDG 格式：`source target [weight]`（DependencyFileParser 确认）。
//! 注意：自环被跳过、孤立节点无法表示——依赖网覆盖之外的对象不参与聚类。

use std::collections::HashMap;

use anyhow::{anyhow, Result};

/// Bunch 运行结果
#[derive(Debug)]
pub struct BunchRun {
    pub mq: f64,
    pub cluster_count: usize,
    pub ms: u128,
    /// 对象 id → 簇号
    pub partition: HashMap<String, usize>,
}

/// 写 MDG 文件（`source target [weight]`，空格分隔）
pub fn write_mdg(path: &str, deps: &[(String, String, u32)]) -> Result<()> {
    let mut s = String::new();
    for (f, t, w) in deps {
        s.push_str(&format!("{} {} {}\n", f, t, w));
    }
    std::fs::write(path, s)?;
    Ok(())
}

/// 运行官方 Bunch（Java）。out_dir/driver_dir 为编译产物目录。
pub fn run_bunch(
    mdg: &str,
    alg: &str,
    runs: usize,
    out_dir: &str,
    driver_dir: &str,
) -> Result<BunchRun> {
    let cp = if cfg!(windows) {
        format!("{};{}", out_dir, driver_dir)
    } else {
        format!("{}:{}", out_dir, driver_dir)
    };
    let out = std::process::Command::new("java")
        .args([
            "-cp",
            &cp,
            "RunBunch",
            mdg,
            alg,
            &runs.to_string(),
        ])
        .output()
        .map_err(|e| anyhow!("执行 java 失败: {}（Bunch 需编译产物 + Java 21）", e))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if !out.status.success() {
        anyhow::bail!("Bunch 运行失败（exit {:?}）: {}", out.status.code(), stderr);
    }
    parse_output(&stdout)
}

/// 解析 RunBunch 输出（SS(i): [a, b, c]）
fn parse_output(text: &str) -> Result<BunchRun> {
    let mut mq = 0.0f64;
    let mut cluster_count = 0usize;
    let mut ms = 0u128;
    let mut partition: HashMap<String, usize> = HashMap::new();

    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("MQ:") {
            mq = v.trim().parse().unwrap_or(0.0);
        } else if let Some(v) = line.strip_prefix("簇数:") {
            cluster_count = v.trim().parse().unwrap_or(0);
        } else if line.contains("总耗时:") {
            let idx = line.find("总耗时:").unwrap();
            let v = line[idx + "总耗时:".len()..].trim();
            ms = v.trim_end_matches("ms").trim().parse().unwrap_or(0);
        } else if line.starts_with("SS(") {
            let close = line
                .find("):")
                .ok_or_else(|| anyhow!("SS 行格式异常: {}", line))?;
            let cid: usize = line[3..close].trim().parse().map_err(|e| {
                anyhow!("SS 簇号解析失败 '{}': {}", &line[3..close], e)
            })?;
            let members = line[close + 2..].trim();
            let members = members
                .trim_start_matches('[')
                .trim_end_matches(']');
            for m in members.split(',') {
                let m = m.trim();
                if !m.is_empty() {
                    partition.insert(m.to_string(), cid);
                }
            }
        }
    }

    if partition.is_empty() {
        anyhow::bail!("Bunch 未输出有效簇分区（stdout: {}）", text);
    }

    Ok(BunchRun {
        mq,
        cluster_count,
        ms,
        partition,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_output() {
        let text = "=== Bunch 聚类结果 ===\n算法: NAHC / 运行次数: 1 / 总耗时: 45ms\nMQ: 2.44704\n簇数: 4\nSS(0): [a, b]\nSS(1): [c]\n";
        let r = parse_output(text).unwrap();
        assert!((r.mq - 2.44704).abs() < 1e-5);
        assert_eq!(r.cluster_count, 4);
        assert_eq!(r.partition.len(), 3);
        assert_eq!(r.partition["a"], 0);
        assert_eq!(r.partition["c"], 1);
        assert_eq!(r.ms, 45);
    }
}
