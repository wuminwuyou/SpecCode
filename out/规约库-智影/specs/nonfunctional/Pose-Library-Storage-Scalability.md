# SmartPose - 非功能需求：姿势库存储可扩展性

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Data-Flow-And-State-Topology](../02-ARCH/Data-Flow-And-State-Topology.md) — Section 5.1 (云端数据流), Section 6.3 (数据版本控制)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2.3 (姿势库服务), Section 5 (部署与扩展策略)
- [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) — Section 5.1 (数据存储资源配置), Section 9.3 (持久卷策略)
- [HPA-AutoScaling-Policy](../04-OPER/HPA-AutoScaling-Policy.md) — Section 3.3 (各服务推荐的主/辅指标), Section 8 (压测验证)
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 5.1 (离线包下载), Section 7 (数据压缩与优化)
- [Edge-AI-Inference-Engine-Selection](../03-ENGR/Edge-AI-Inference-Engine-Selection.md) — Section 5.2 (量化策略)
- [Vision-and-Business-Goals](../01-PROD/Vision-and-Business-Goals.md) — Section 3.2 (阶段性业务目标)
- [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) — Section 4 (测试场景设计)
- [Disaster-Recovery-And-MultiAZ](./Disaster-Recovery-And-MultiAZ.md) — Section 5 (备份与异地复制)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 姿势库存储系统的可扩展性规范，覆盖从单姿势内容模型到 24 个月容量曲线的完整存储规划，确保：
- **容量增长可预测** — 姿势数、版本历史、用户下载驱动的容量增长可外推、可预判
- **访问性能稳定** — 搜索、列表、离线包下载在 500+ 姿势与 100k MAU 下保持稳定
- **分发成本可控** — CDN 带宽与对象存储成本在预算内，压缩/去重/分层持续降本
- **版本可追溯** — 每个姿势的多版本资产可审计、可回滚、可归档

### 1.2 核心诉求

| 诉求 | 说明 | 验收口径 |
|------|------|----------|
| **容量增长可预测** | 姿势数 × 资产体积推导容量曲线，6/12/18/24 个月可外推 | 季度容量评审输出 ≤ 1 天 |
| **访问性能稳定** | 列表/搜索/详情 P99 < 500ms；离线包下载不因热点骤增劣化 | Cloud-API-P99-Latency-SLA §3.1 |
| **分发成本可控** | CDN 出站与对象存储成本纳入月度预算并预警 | 月成本报表 + 预算告警 |
| **版本可追溯** | 版本历史、资产 checksum、变更人审计信息完整 | 任一姿势可回滚 ≥ 3 版本 |

### 1.3 适用范围

- 覆盖姿势库的 **PostgreSQL（元数据）、Elasticsearch（搜索）、MinIO/S3（对象存储）、CDN（内容分发）** 四类存储介质；市场第三方创作者姿势资产（MinIO）纳入同一治理。
- 存储组件（StatefulSet）**禁止 HPA**，容量治理走计划内维护（Deployment-And-Resource-Limits §5, §9.3），本文档聚焦存储侧而非副本侧。

---

## 2. 存储数据模型与体积分解

### 2.1 单姿势内容清单

每个姿势由 17 关键点模型文件与图片/视频/音频资产组成（Cloud-Backend-Microservices §2.3 pose_versions / pose_assets 表）。

| 资产 | 类型 | 典型体积 | 存储介质 | 说明 |
|------|------|----------|----------|------|
| **17 关键点模型** | `model_file` (TFLite, INT8) | 8.5 MB | MinIO | 强制 < 10MB（Edge-AI §5.1） |
| **关键点标准数据** | `pose_data.json` | 12 KB | MinIO | 关键点 + 角度约束 + 容差 |
| **元数据** | `metadata.json` | 8 KB | MinIO | 语言、版本、清单 |
| **缩略图** | `thumbnail` | 45 KB | MinIO + CDN | 列表页展示 |
| **预览图** | `preview_image` | 300 KB | MinIO + CDN | 详情页展示 |
| **引导视频** | `guide_video` | 5.0 MB | MinIO + CDN | 压缩版，时长 ≤ 60s |
| **音频引导** | `audio_guide` | 0.5 MB × N 语言 | MinIO + CDN | Phase 2 起中/英/日/韩 4 语言（Vision §3.2） |

> **单姿势有效对象体积**：全语言在线资产约 **16 MB**；离线包取当前语言压缩子集，约 **14.8 MB（14,800,000 字节）**，与 Edge-Cloud-Protocol-Specs §5.1 离线包示例一致。

### 2.2 版本与资产版本化

| 对象 | 版本化方式 | 保留策略 |
|------|------------|----------|
| **姿势主数据** | `poses.version` 语义版本 `major.minor.patch` | 常驻 PG 主表 |
| **模型与关键点** | `pose_versions`，每版本一条（model_file_url + model_checksum） | 在线保留最近 3 版本，180 天后归档 |
| **资产文件** | MinIO 对象版本（S3 Versioning） | 单对象保留最近 5 版本 |
| **离线包** | 包级 `version` + 文件级 `checksum` | 按版本可回滚（Data-Flow §6.3） |

版本历史驱动容量增长：模型文件（8.5 MB）是版本迭代的主要增量和主导存储项，见 Section 3。

### 2.3 存储介质划分

```
┌─────────────────┐  ┌─────────────────┐  ┌─────────────────┐  ┌─────────────────┐
│   PostgreSQL    │  │  Elasticsearch  │  │    MinIO/S3     │  │       CDN       │
│  元数据 ssd-gp3 │  │  搜索 ssd-gp3   │  │  对象 hdd-gp3   │  │  分发 cdn 边缘  │
│  主1+从1×100Gi  │  │  3 节点×100Gi   │  │  4 节点×500Gi   │  │  缓存+签名URL   │
│  poses/版本/资产│  │  全文/过滤/排序 │  │  模型/图片/视频 │  │  缩略图/视频/  │
│                 │  │                 │  │  音频+市场姿势  │  │  音频/离线包    │
└─────────────────┘  └─────────────────┘  └─────────────────┘  └─────────────────┘
```

---

## 3. 容量增长模型

### 3.1 规模预测（姿势数 × 资产体积）

依据 Vision §3.2（Phase 1 基础姿势、Phase 2 500+ 专业姿势、Phase 3 100+ 第三方创作者）推导容量曲线。**计算口径**：

```
有效对象体积/姿势 ≈ 模型(8.5 MB × 平均 4 版本) + 其他资产(7.5 MB × 1 份)
                 ≈ 41 MB ≈ 0.04 GB
```

| 时间点 | 阶段 | 姿势数 | MinIO 有效累计 | 占容量上限 (4×500GiB) |
|--------|------|--------|----------------|------------------------|
| **T0 基线** | Phase 1 完成（第 3 月） | 50 | ~2.0 GB | ~0.1% |
| **第 6 个月** | Phase 2 增长中 | 300 | ~12.3 GB | ~0.6% |
| **第 12 个月** | Phase 3 启动 | 550 | ~22.5 GB | ~1.1% |
| **第 18 个月** | Phase 3 完成（100+ 创作者） | 600 | ~24.6 GB | ~1.2% |
| **第 24 个月** | 规模化期 | 800（含 ~200 市场姿势） | ~32.8 GB | ~1.6% |

容量外推：`T0 2.0GB → 6月 12.3GB → 12月 22.5GB → 18月 24.6GB → 24月 32.8GB`，曲线近线性增长。

**结论**：姿势库**净容量**在 24 个月内仅占 MinIO 上限约 1.6%，物理上限充足；真实扩展压力集中于**版本/市场视频归档增长、CDN 分发带宽、端侧缓存占用**（见 3.2 与 Section 7）。容量治理的重心因此从"扩容"转向"生命周期与成本"。

### 3.2 用户侧存储（离线包下载量、端侧缓存）

| 用户类型 | 解锁姿势数 | 端侧缓存上限 | 缓存策略 |
|----------|------------|--------------|----------|
| **免费版** | 30 个基础姿势（Vision §6.2） | 500 MB | LRU 淘汰，保底最近 20 个使用姿势 |
| **高级版** | 全姿势库 | 1 GB | LRU + 手动固定收藏 |

月离线包下载流量 = `MAU 100,000 × 人均 4 姿势 × 14.8 MB ≈ 5.9 TB / 月`。

- 单姿势离线包 14.8 MB，解压后端侧占用 ~30 MB（模型 + 资产）；端侧复用已有资产（同一模型多姿势共用），仅下载增量。
- 下载呈长尾分布：顶部 5% 热门姿势承载 > 60% 下载量（见 Section 6.5）。

---

## 4. 对象存储扩展策略

### 4.1 MinIO 现状与热/温/冷分层

MinIO 4 节点 × 500Gi，`hdd-gp3` 低频存储类（Deployment §5.1）。按访问频率分三层：

| Tier | 数据范围 | 存储位置 | 管理动作 |
|------|----------|----------|----------|
| **热 (Hot)** | 最近 30 天发布/更新姿势 + 下载 Top 5% 热门 | MinIO 热桶 | CDN 预取，常驻 |
| **温 (Warm)** | 已发布 > 30 天、访问正常 | MinIO 原桶（`hdd-gp3`） | 默认路径 |
| **冷 (Cold)** | 历史版本、下架姿势、归档备份 | `obs-csi` 归档桶 / Glacier | 生命周期自动迁移 |

### 4.2 生命周期策略

```json
{
  "rules": [
    { "id": "tier-cold", "prefix": "poses/",
      "filter": { "tag": { "key": "tier", "value": "cold" } },
      "transitions": [ { "days": 90, "storage_class": "GLACIER" } ],
      "expiration": { "days": 3650 } },
    { "id": "archive-old-versions", "prefix": "poses/",
      "noncurrent_version_transitions": [ { "noncurrent_days": 180, "storage_class": "GLACIER" } ] }
  ]
}
```

- 对象打 `tier=cold` 标签（下架/归档时由 Pose Service 写入），90 天后迁移归档层；非当前版本（历史版本）180 天后自动降冷。

### 4.3 85% 阈值触发扩容流程

Deployment §9.3 规定 MinIO 按 **85% 用量触发扩容评估**：

```
MinIO 用量 ≥ 85%（容量监控告警）
   │
   ▼
[容量评估, ≤3 天]  趋势外推90天 / 热温冷分层扫描 / 未标记对象核查 / 成本对比
   │
   ▼
[选择扩容路径]    A 温→冷迁移(首选) → B 历史版本归档 obs-csi → C 节点扩容 4→6(计划内维护)
   │
   ▼
[更新容量基线，重算 85% 阈值]
```

> 依据 Section 3.1 预测，姿势库净容量 24 个月内不达 85%；该流程主要防御市场视频膨胀、异常上传与备份叠加等非预期增长。扩容走 StatefulSet 计划内维护，**不启用 HPA**（Deployment §5, §9.3）。

### 4.4 S3 Intelligent-Tiering 方案

对访问模式不稳定的姿势资产启用智能分层，由系统按访问频率自动迁移：

| 层 | 判据（监控窗口） | 迁移方向 | 说明 |
|----|------------------|----------|------|
| `Standard` | 任意时刻 | — | 新上传对象默认层 |
| `IA-30` | 30 天平均访问 < 1 次/天 | Standard → IA-30 | 自动迁移，秒级取回 |
| `Archive-90` | 90 天平均访问 < 1 次/月 | IA-30 → Archive-90 | 低频，取回有冷启动延迟 |

- 仅对**大对象**（> 128 KB：模型/视频/离线包）启用，小对象（缩略图/JSON）维持单一层。
- 与 4.2 生命周期规则并存：智能分层处理访问模式波动，生命周期规则处理确定性归档。

### 4.5 CDN 预取与缓存失效

| 场景 | 动作 |
|------|------|
| 热门姿势发布/更新 | 发布 `pose.published` 事件后预取 thumbnail/preview/video |
| 版本更新 | 生成带版本号的新 URL（immutable），旧 URL 按 TTL 自然过期 |
| 下架/回滚 | 包与预览 URL 立即强制失效（purge） |

| 资产 | Cache-Control |
|------|---------------|
| 缩略图 / 预览图 | `public, max-age=604800, immutable` |
| 引导视频 / 音频 | `public, max-age=604800` |
| 离线包 | `private, max-age=3600`（签名 URL，Edge-Cloud §5.1） |

---

## 5. 索引与查询扩展

### 5.1 Elasticsearch 分片策略

ES 3 数据节点、每节点 100Gi `ssd-gp3`（Deployment §5.1）。索引模板：

```json
{
  "index_patterns": ["poses-*"],
  "settings": {
    "number_of_shards": 3,
    "number_of_replicas": 1,
    "routing.allocation.require.box_type": "hot"
  },
  "mappings": {
    "properties": {
      "type":       { "type": "keyword" },
      "difficulty": { "type": "integer" },
      "status":     { "type": "keyword" },
      "view_count": { "type": "integer" },
      "tags":       { "type": "keyword" },
      "created_at": { "type": "date" }
    }
  }
}
```

| 项 | 值 | 依据 |
|----|-----|------|
| 主分片数 | 3（= 数据节点数） | 分布均衡，避免单节点过热 |
| 副本数 | 1 | 高可用，总分片 6 |
| 单分片容量 | ≤ 30 GB（~500 万文档） | 超限 rollover 新索引 |
| 单索引上限 | 3 主分片 × 30 GB = 90 GB | 接近磁盘水位前 rollover |

### 5.2 按语言 / 标签 / 类型分索引

| 索引 | 内容 | 用途 |
|------|------|------|
| `poses-main` | 结构化字段（type/difficulty/status/统计） | 过滤与排序主入口 |
| `poses_zh` / `poses_en` / `poses_ja` / `poses_ko` | 多语言名称/描述/标签文本 | 全文搜索，按 `Accept-Language` 路由 |
| `pose_tags` | 标签词条与热度 | 标签过滤、热榜聚合 |

- 语言索引避免单索引 mapping 字段膨胀（Phase 2 起 4 语言，Vision §3.2）。
- 同一姿势跨索引由 `pose_id` 关联，写路径经 Kafka `pose.published` 事件同步（Data-Flow §5.1）。

### 5.3 冷热分离

| 索引层 | 范围 | 存储 | 管理 |
|--------|------|------|------|
| **热索引** | 最近 90 天发布的姿势 | `ssd-gp3` 热节点 | 搜索主入口 |
| **冷索引** | 90 天前发布的姿势 | 冷节点 / 归档 | 每月滚动，下架姿势迁移 |

### 5.4 PostgreSQL 归档策略

| 表 | 归档动作 | 触发条件 |
|----|----------|----------|
| `poses` | 常驻，不归档 | 在线姿势全量 |
| `pose_versions` | 非激活旧版本归档至对象存储（JSONB 导出） | `is_active=false` 且版本号倒数 > 3 |
| `pose_assets` | 关联下架姿势的资产软删除 + 迁移冷层 | 姿势下架 |

- 归档在**计划内维护窗口**执行，避免在线 IO 抖动（Deployment §9.3）；查询路径：在线搜索走 ES（§5.2），历史回滚走 `pose_versions`（最近 3 版本），深层归档走对象存储。

---

## 6. 离线包分发优化

### 6.1 打包与压缩策略

离线包约 **14.8 MB（14,800,000 字节）**，包内结构（Edge-Cloud-Protocol-Specs §5.1 manifest 语义）：

```
pose_001_v2.1.0.zip
├── pose_model.tflite     8.5 MB   (INT8，ZIP 用 store 不重复压缩)
├── pose_data.json        12 KB
├── metadata.json          8 KB
├── preview.png          300 KB    (WebP)
├── guide_video.mp4      5.0 MB    (HEVC，720p，≤ 60s)
├── audio_guide_zh.mp3   500 KB
└── MANIFEST.json          5 KB    (文件级 checksum 清单)
```

| 压缩项 | 方案 | 收益 |
|--------|------|------|
| 模型 | INT8 量化（Edge-AI §5.2） | -75% vs FP32 |
| 图片 | WebP / AVIF 转码 | -25~30% |
| 视频 | H.264 → HEVC，720p 上限 | -50% |
| JSON | 紧凑序列化 + deflate | -60% |

### 6.2 增量包（仅模型变更部分）

- **文件级增量**：端侧已有 `pose_data.json` / `audio_guide_zh.mp3` 时，仅下载变更文件（manifest 对比，Edge-Cloud §7.2 增量同步原则）。
- **典型场景**：仅模型迭代 → 增量包 ≈ 8.5 MB（vs 14.8 MB 完整包，节省 ~42%）；仅关键点/元数据变更 → 增量包 < 100 KB。端侧以 MANIFEST.json 逐文件校验合并。

### 6.3 签名与校验

| 机制 | 实现 | 说明 |
|------|------|------|
| 文件级 checksum | SHA-256，manifest 逐文件记录 | 防损坏，断点续传校验 |
| 包级校验 | 包级 SHA-256（`package_size_bytes` + `checksum`） | 与 Edge-Cloud §5.1 一致 |
| 内容签名 | Ed25519 私钥签名 MANIFEST，客户端内置公钥验签 | 防篡改与中间人替换 |

### 6.4 CDN 边缘缓存

- 包 URL 含版本号 → 边缘节点 `immutable` 缓存；签名 URL 有效期 `expires_in=3600` 秒（Edge-Cloud §5.1）；边缘缓存与热度联动，Top 姿势包预置边缘节点。

### 6.5 下载热点治理

| 治理项 | 机制 |
|--------|------|
| 热点预生成 | 热门姿势离线包预生成并缓存产物，避免实时打包 |
| 打包任务限流 | Pose Service 单副本同时最多 2 个打包任务（Deployment §4.2） |
| 网关全局限流 | 全局限流 10000 req/min（Cloud-Backend-Microservices §2.1） |
| 大促预热 | 新品季（峰值 ×3）提前 1-2 天预取/预生成（Deployment §7.1） |
| 打包负载扩容 | 打包为突发负载，由 Pose Service HPA CPU/QPS 信号响应（HPA §3.3） |

---

## 7. 成本控制

### 7.1 存储成本模型

以 24 个月规模（Section 3.1）估算月度成本（单价为示例量级，以实际云账单为准）：

| 成本项 | 单价（示例） | 24 个月用量 | 月成本（示例） |
|--------|--------------|--------------|----------------|
| MinIO 主存储（`hdd-gp3`） | $0.015 / GiB / 月 | ~33 GiB | ~$0.5 |
| ES 索引（`ssd-gp3`） | $0.10 / GiB / 月 | ~6 GiB | ~$0.6 |
| PG 元数据（`ssd-gp3`） | $0.10 / GiB / 月 | ~2 GiB | ~$0.2 |
| **CDN 出站（离线包）** | $0.08 / GB | ~5.9 TB | **~$470** |
| DR 异地复制 | $0.023 / GiB / 月 | ~33 GiB | ~$0.8 |

> **关键结论**：对象存储与数据库成本占比极低；**CDN 出站带宽是主导成本（约 99%）**，成本治理重心是压缩下载流量与提升边缘命中率，而非存储容量本身。

### 7.2 压缩与去重收益

| 措施 | 降本收益 |
|------|----------|
| INT8 量化模型 | 模型体积 -75%，下载流量同步下降 |
| 图片/视频转码 | 视频 -50%，图片 -25~30% |
| 增量包分发 | 变更分发流量 -40~90% |
| **模型去重** | 多姿势共用 17 关键点基座模型，上传按 SHA-256 判重 |
| CDN 边缘命中 | 命中率 ≥ 90%，回源带宽 < 10% |

### 7.3 预算与预警

| 预算项 | 月度预算（示例） | 告警阈值 |
|--------|------------------|----------|
| CDN 出站带宽 | $500 | ≥ 80% WARN；≥ 100% CRITICAL |
| 对象存储 | $100 | ≥ 80% WARN |
| 数据库存储 | $200 | ≥ 80% WARN |

- 成本归属按命名空间 × 资产类型打标（Deployment §10.3），月粒度成本报表。
- 下载流量异常抬升（Top 5% 姿势出站环比 > 30%）触发热点复核与增量包治理。

---

## 8. 可观测与治理

### 8.1 存储用量监控

| 指标 | 来源 | 采集间隔 | 说明 |
|------|------|----------|------|
| MinIO 桶容量 / 对象数 / 版本数 | MinIO Prometheus exporter | 30s | 核心容量信号 |
| MinIO 热/温/冷分层占比 | 生命周期标签聚合 | 1h | 分层健康度 |
| ES 索引大小 / 分片数 / segment 数 | ES `_cat/indices` + metrics | 30s | 分片与磁盘水位 |
| PG 表大小（poses / pose_versions / pose_assets） | `pg_stat_user_tables` | 1m | 归档判定依据 |
| CDN 出站流量 / 命中率 | CDN 报表 | 1h | 成本与分发健康度 |
| 离线包打包任务数 / 队列深度 | Pose Service Micrometer | 30s | 打包负载 |

### 8.2 容量告警阈值

| 对象 | 阈值 | 级别 | 动作 |
|------|------|------|------|
| MinIO 用量 | ≥ 75% | WARN | 评估分层/归档（§4.2） |
| **MinIO 用量** | **≥ 85%** | **CRITICAL** | 触发扩容评估（Deployment §9.3，§4.3） |
| ES 磁盘水位 | ≥ 85%（写保护 watermark） | CRITICAL | 迁移/rollover/清理 |
| ES 分片数 | > 1000 | WARN | 拆分/重建索引 |
| PG `pose_versions` 表 | > 50 GiB | WARN | 执行归档策略（§5.4） |
| CDN 出站 | > 预算 80% | WARN | 增量包/转码/热点治理（§7.3） |

### 8.3 配额与治理

| 配额项 | 值 | 说明 |
|--------|-----|------|
| 单姿势资产上限 | ≤ 50 MB | 含全部语言，超限拒绝上传 |
| 引导视频 | 时长 ≤ 60s，体积 ≤ 20 MB | 720p 上限 |
| 音频 | ≤ 1 MB / 语言 | 4 语言上限 |
| 创作者上传速率 | 20 MB / min（网关限流） | 防批量恶意灌入 |
| 对象命名 | `poses/{pose_id}/{version}/{asset_type}/{lang}` | 生命周期规则前缀对齐 |

### 8.4 与 HPA 的关系（存储侧治理独立于副本侧）

- **存储组件禁止 HPA**：PostgreSQL / Elasticsearch / MinIO 扩容走 StatefulSet 计划内维护（Deployment §5, §9.3），与业务微服务 HPA 完全解耦。
- **打包负载由 HPA 承接**：Pose Service 离线包打包为突发 CPU 负载，由 CPU/QPS 信号触发 HPA 2→8（HPA §3.3），但存储容量不因打包而扩缩。
- **压测联动**：存储容量与性能验证纳入 Load-And-Stress-Testing-Suite §4 场景（大对象并发上传、多版本并发读、ES 重建索引）。

---

## 9. 与容灾联动

### 9.1 异地复制

- MinIO 存储桶启用**异步桶级复制**至 DR 区域，覆盖姿势资产、离线包产物与市场姿势（Disaster-Recovery-And-MultiAZ §5 备份与异地复制）。
- 复制链路由 Kafka `pose.published` / `pose.updated` 事件驱动一致性校验（Data-Flow §5.1）。
- 下架姿势在 DR 侧保留 30 天后才清理，规避跨区域删错风险。

### 9.2 版本保留与恢复

| 项 | 策略 | 说明 |
|----|------|------|
| 对象版本保留 | 生产保留最近 5 版本 | S3 Versioning，防误删/覆盖 |
| DR 保留 | 复制副本保留 30 天 | 灾难恢复窗口内可回溯 |
| 每日快照 | 对象存储每日快照 → `obs-csi` 归档桶 | 独立于主/DR 存储 |
| 恢复演练 | 季度抽取 10 个姿势校验 checksum 与版本完整性 | 纳入 DR 演练计划 |

- **RPO/RTO 目标**以 Disaster-Recovery-And-MultiAZ §4.2 为准；本规范保障"姿势资产可复制、可校验、可恢复"的输入条件。

---

## 10. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Operations Team |

---

*本文档是 SmartPose 姿势库存储可扩展性的权威规范，数据流与版本控制请参考 [Data-Flow-And-State-Topology](../02-ARCH/Data-Flow-And-State-Topology.md) Section 5.1（云端数据流）与 Section 6.3（数据版本控制），姿势库服务实现参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.3（姿势库服务），存储资源配置以 [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) Section 5.1（数据存储资源配置）与 Section 9.3（持久卷策略）为权威来源，打包负载扩缩容参考 [HPA-AutoScaling-Policy](../04-OPER/HPA-AutoScaling-Policy.md) Section 3.3（各服务推荐的主/辅指标），离线包协议参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 5.1（离线包下载），模型量化参考 [Edge-AI-Inference-Engine-Selection](../03-ENGR/Edge-AI-Inference-Engine-Selection.md) Section 5.2（量化策略），容量与商业目标参考 [Vision-and-Business-Goals](../01-PROD/Vision-and-Business-Goals.md) Section 3.2（阶段性业务目标），存储压测参考 [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) Section 4（测试场景设计），容灾联动参考 [Disaster-Recovery-And-MultiAZ](./Disaster-Recovery-And-MultiAZ.md) Section 5（备份与异地复制）。*
