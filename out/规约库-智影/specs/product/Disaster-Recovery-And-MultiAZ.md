# SmartPose - 非功能需求：容灾与多可用区部署

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) — Section 2.1 (环境划分), Section 8 (Pod 调度与高可用), Section 9 (节点池与存储类)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 1.2 (架构原则), Section 2.1 (网关限流), Section 3 (服务间通信与事件驱动)
- [Vision-and-Business-Goals](../01-PROD/Vision-and-Business-Goals.md) — Section 9.3 (技术健康指标)
- [Prometheus-Grafana-Metrics](../04-OPER/Prometheus-Grafana-Metrics.md) — Section 5 (告警规则), Section 8 (SLO 与错误预算)
- [HPA-AutoScaling-Policy](../04-OPER/HPA-AutoScaling-Policy.md) — Section 6 (与 Cluster Autoscaler 联动)
- [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) — Section 3.1 (下载超时配置), Section 4.2 (重试策略)
- [Cloud-API-P99-Latency-SLA](./Cloud-API-P99-Latency-SLA.md) — Section 3.1 (各API延迟目标)
- [Integration-And-Contract-Testing](../05-QUAL/Integration-And-Contract-Testing.md) — Section 4 (故障注入测试)
- [Pose-Library-Storage-Scalability](./Pose-Library-Storage-Scalability.md) — Section 4 (容量演进)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端的**容灾（Disaster Recovery）**与**多可用区（Multi-AZ）**部署规范，覆盖生产与异地热备集群的部署形态、数据容灾、故障切换与降级策略，确保：
- 生产环境具备故障域隔离能力，任一可用区（AZ）故障不影响整体可用性
- 数据具备完整备份与多级复制能力，关键数据丢失风险受控
- 故障可探测、可决策、可编排，切换路径清晰，恢复时间可度量
- 与监控告警（Prometheus-Grafana-Metrics）、自动扩缩容（HPA-AutoScaling-Policy）及部署资源（Deployment-And-Resource-Limits）联动闭环

### 1.2 容灾目标与业务连续性

SmartPose 是实时姿势指导应用，用户在训练会话中依赖毫秒级反馈与云端姿势库。业务连续性目标：即使发生 AZ、机房乃至区域级故障，也要在最短时间恢复核心链路，将**数据丢失量**与**服务中断时长**压缩到可接受范围。

```
Region-A（主，ap-southeast-1）            Region-B（备，ap-east-1）
生产集群 多AZ ≥12 节点  ──跨地域异步复制──▶  dr 异地热备集群 ≥6 节点
AZ-A / AZ-B / AZ-C（故障域隔离）             异步复制生产数据，季度 DR 演练
```

- **主集群**：多 AZ 生产集群，≥ 12 节点（app 池 6、data 池 4、storage 池 2、obs/system 池各 1，Deployment §9.1），承载全部业务流量。
- **备集群**：`dr` 异地热备集群，≥ 6 节点，持续异步复制生产数据，仅承载 DR 演练与故障接管（Deployment §2.1）。
- **可用性承诺**：系统可用性 ≥ 99.9%（Vision-and-Business-Goals §9.3），滚动 30 天窗口错误率 ≤ 0.1%（Prometheus-Grafana-Metrics §8.1）。

### 1.3 术语定义

| 术语 | 定义 |
|------|------|
| **RPO** | Recovery Point Objective，可容忍的最大数据丢失量（时间），即"能找回多早的数据" |
| **RTO** | Recovery Time Objective，可容忍的最大服务中断时长，即"多快能恢复" |
| **MTD** | Maximum Tolerable Downtime，业务可承受的最大总停机时长，覆盖 RTO + 校验 + 回切全过程 |
| **AZ** | Availability Zone，独立电力/网络的物理故障域 |
| **Multi-AZ** | 业务副本跨多个 AZ 分布，单一 AZ 故障不影响整体可用性 |
| **跨地域复制** | 主备集群间的异步数据复制，用于区域级容灾 |

---

## 2. 容灾目标

### 2.1 RTO / RPO 目标总表

容灾目标按服务重要性分三档：**核心服务**为面向用户的实时链路，**数据中间件**为有状态底座，**对象存储**为内容资产底座。

| 服务类别 | 覆盖组件 | 目标 RTO | 目标 RPO |
|----------|----------|----------|----------|
| **核心服务** | API Gateway + 8 个业务微服务 | ≤ 15 分钟 | ≤ 5 分钟 |
| **数据中间件** | PostgreSQL / Redis / Kafka / Elasticsearch / ClickHouse | ≤ 30 分钟 | ≤ 15 分钟 |
| **对象存储** | MinIO（模型、图片、视频、音频资产） | erasure coding + 异地副本保障 | 跨域复制分钟级（≤ 5 分钟滞后） |

> **口径**：以上为 **AZ 故障及以内**场景的服务级承诺（详见 Section 4.2）。跨区域接管（dr 集群）以 4.2 为准，所有场景最终由 **MTD ≤ 4 小时** 兜底。

### 2.2 MTD 与 SLA 对齐

| 项 | 目标 | 说明 |
|----|------|------|
| **MTD（最大可容忍停机）** | ≤ 4 小时 | 覆盖故障探测、切换、数据校验、回切的完整业务中断窗口 |
| **系统可用性 SLA** | ≥ 99.9% | 滚动 30 天窗口，与 Vision-and-Business-Goals §9.3 对齐 |
| **错误预算** | 30 天 ≈ 43.2 分钟 | `0.1% × 30d`，燃烧率告警见 Prometheus-Grafana-Metrics §8.3 |
| **云 API P99** | < 500ms | 故障期间优先保障核心读链路（Cloud-API-P99-Latency-SLA §3.1） |

**换算**：99.9% 可用性 → 年化中断 ≤ 8.76 小时；若每次 AZ 故障恢复耗时 15 分钟，全年 AZ 级故障不得超过 ~35 次，需靠多 AZ 打散 + 快速切换持续收敛。

---

## 3. 多可用区部署

### 3.1 多AZ部署

生产集群所有工作负载**必须**跨可用区分布，实现故障域隔离。调度约束以 Deployment-And-Resource-Limits §8.1 为基础扩展：

| 约束 | 配置 | 适用对象 | 目的 |
|------|------|----------|------|
| **拓扑分布** | `topologySpreadConstraints`，`topologyKey=zone`，**maxSkew=1** | 全部业务 Deployment | 同服务副本跨 AZ 均匀打散 |
| **反亲和** | `podAntiAffinity preferred`（同服务不共节点） | 业务副本 | 单节点故障不带走多个副本 |
| **Zone 级反亲和** | `podAntiAffinity required`（主从不共 AZ） | StatefulSet 数据中间件 | 单 AZ 故障不丢主从 |
| **节点选择** | `nodeSelector`：业务→`app`，数据库→`data` | 全部工作负载 | 与 Deployment §9.1 节点池对齐 |
| **PDB** | `minAvailable` 见 Deployment §8.2 | 全部工作负载 | 故障/维护期保底副本 |

**业务 Pod 跨 AZ 打散示例（pose-service）**：

```yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: pose-service
  namespace: smartpose-core
spec:
  replicas: 6                     # Deployment §4.1 权威值
  selector:
    matchLabels:
      app.kubernetes.io/name: pose-service
  template:
    metadata:
      labels:
        app.kubernetes.io/name: pose-service
        app.kubernetes.io/part-of: smartpose
    spec:
      topologySpreadConstraints:                # 跨 AZ 打散，maxSkew=1
        - maxSkew: 1
          topologyKey: topology.kubernetes.io/zone
          whenUnsatisfiable: DoNotSchedule      # 打散失败宁可挂起，不得堆叠单 AZ
          labelSelector:
            matchLabels:
              app.kubernetes.io/name: pose-service
      affinity:
        podAntiAffinity:
          preferredDuringSchedulingIgnoredDuringExecution:
            - weight: 100
              podAffinityTerm:
                topologyKey: kubernetes.io/hostname
                labelSelector:
                  matchLabels:
                    app.kubernetes.io/name: pose-service
      nodeSelector:
        nodegroup: app
```

**数据中间件（StatefulSet）**同样启用 `podAntiAffinity required`（主从不共 AZ）+ `topologySpreadConstraints`（maxSkew=1）跨 AZ 打散。AZ 分布要求如下（Deployment §5.1）：

| 组件 | 副本布局 | AZ 约束 |
|------|----------|---------|
| **PostgreSQL（×6 业务库）** | 主 1 + 从 1 | 主从不共 AZ，同步复制（`synchronous_commit=on`） |
| **Redis** | 主 1 + 从 2 | 主与至少 1 从不共 AZ |
| **Kafka** | 3 broker，`replication.factor=3` | 每个 broker 独立 AZ |
| **Elasticsearch** | 3 数据节点，`replicas=1` | 主/副本分片不共 AZ |
| **MinIO** | 4 节点分布式 | 跨 AZ 打散，erasure coding 冗余 |
| **ClickHouse** | 2 节点 Replicated | 副本不共 AZ |

### 3.2 网络与网关

| 层级 | 组件 | 高可用设计 |
|------|------|------------|
| **入口** | 多 AZ LB | 绑定多 AZ 子网，单 AZ 子网故障自动摘除 |
| **网关** | Ingress-NGINX（DaemonSet，Deployment §6） | 每 AZ ≥ 1 实例，LB 健康检查自动分流 |
| **服务路由** | API Gateway（2~6 副本，Guaranteed） | 副本跨 AZ 打散，PDB 50% 保底（Deployment §8.2） |
| **DNS** | 云 DNS | TTL 预置 300s，异常时人工切记录至 dr 集群 |

**DNS 故障切换前置条件**：生产记录 TTL = 300s，**预先**设为 60s；LB 健康检查 10s/3 次（30s 判定失效）；首选 LB 流量切换（多 AZ 自动摘除），次选 DNS 切换（区域级）；dr 集群预置独立 LB 与 DNS 记录，演练/接管时直接启用。

---

## 4. 故障恢复目标

### 4.1 RTO / RPO 权威矩阵

按组件细化 RTO / RPO 目标（与 Section 2.1 对齐，故障恢复场景表见 4.2）：

| 组件 | 容灾机制 | 目标 RTO | 目标 RPO |
|------|----------|----------|----------|
| **API Gateway + 8 微服务** | 无状态副本跨 AZ + HPA | ≤ 15 min | 0（无状态） |
| **PostgreSQL 16** | 主从同步复制 + WAL 归档 | ≤ 30 min | ≤ 15 min |
| **Redis 7.2** | 哨兵 + AOF + 从库 | ≤ 30 min | ≤ 15 min |
| **Kafka 3.6** | 3 副本 ISR + MirrorMaker | ≤ 30 min | ≤ 15 min |
| **Elasticsearch 8.10** | 分片副本跨 AZ | ≤ 30 min | ≤ 15 min |
| **ClickHouse** | ReplicatedMergeTree 副本 | ≤ 30 min | ≤ 15 min |
| **MinIO** | erasure coding + 站点复制 | 分钟级自动重建 | 跨域 ≤ 5 min |
| **可观测性（Prometheus/Loki/Jaeger）** | 降级容忍，非关键链路 | ≤ 4 h（MTD） | 可容忍丢失 |

### 4.2 故障恢复时间目标

各级故障的探测与恢复时间预算。**L1/L2 由 Kubernetes 自愈自动完成**，L3 及以上进入人工决策与编排（Section 6）：

| 故障等级 | 故障场景 | 探测时间 | 恢复动作 | 目标 RTO | 目标 RPO |
|----------|----------|----------|----------|----------|----------|
| **L1** | 单 Pod / 单副本崩溃 | ≤ 1 min（探针） | K8s 自动重建，PDB 保底（Deployment §8.2） | ≤ 5 min | 0 |
| **L2** | 单节点宕机 | ≤ 2 min（NodeNotReady） | Pod 自动迁移至同 AZ 其余节点 / 跨 AZ | ≤ 10 min | 0 |
| **L3** | **单 AZ 故障** | ≤ 5 min（同 AZ ≥2 节点 NotReady） | LB 摘除故障 AZ，中间件主从提升 | 核心 ≤ 15 min / 中间件 ≤ 30 min | 核心 ≤ 5 min / 中间件 ≤ 15 min |
| **L4** | **单机房 / 单 Region 故障** | ≤ 10 min（主集群全 AZ 不可用） | 启用 dr 异地热备接管（runbook，6.2） | 核心 ≤ 30 min / 中间件 ≤ 45 min | ≤ 15 min |
| **L5** | **区域级（主备同时不可用）** | ≤ 15 min | 备份恢复 + 业务降级（Section 8） | 全业务 ≤ 4 h（MTD） | ≤ 30 min |

> **关键承诺**：L3（AZ 故障）是最频繁的大规模故障场景，核心服务 RTO ≤ 15 min 为**硬性 SLA**。L4/L5 为极端场景，由 dr 集群与备份体系兜底，最终由 MTD ≤ 4 h 约束。

---

## 5. 数据容灾

### 5.1 备份策略

数据备份采用"**每日全量 + 每小时增量 + 连续 WAL 归档**"三层结构，全部备份卷**每日快照 + 异地复制**（Deployment §9.3 备份卷策略，存储类 `obs-csi` 无限容量）：

| 层 | 类型 | 频率 | 保留周期 | 存储位置 |
|----|------|------|----------|----------|
| **L1 全量** | `pg_basebackup` / 文件级全量 | 每日 01:00 | 30 天 | `obs-csi`（异地复制） |
| **L2 增量** | 增量备份 | 每小时 | 14 天 | `obs-csi` |
| **L3 WAL 归档** | `archive_command` → 对象存储 | 连续 | 14 天（支持 PITR） | `obs-csi` |
| **L4 月全量** | 全量 + 归档 | 每月 1 日 | 12 个月（合规） | 冷归档桶 |
| **快照复制** | 存储卷每日快照 | 每日 | 30 天 | 异地 Region 快照副本 |

**备份调度**：全量备份以 CronJob 执行（`schedule: "0 1 * * *"`，每日 01:00），命令 `pg_basebackup -D /backup -Ft -z -Xs -P`，备份卷挂载 `obs-csi` PVC（每日快照 + 异地复制）。

**备份覆盖率要求**：6 个业务库、Redis AOF、ES 索引快照、ClickHouse 分区、MinIO 站点复制均纳入调度；**备份成功率 ≥ 99.5%（周粒度）**，任一备份失败触发告警（Section 9.1）。

### 5.2 复制策略

| 复制维度 | 机制 | 语义 | 一致性 |
|----------|------|------|--------|
| **跨 AZ 同步复制** | PG `synchronous_commit=on`（≥1 同步从）；Kafka `acks=all` + `min.insync.replicas=2`；Redis 主从同步 | 主库提交即确认 | 跨 AZ 主从零丢失 |
| **跨地域异步复制** | PG 流复制 → dr 从库；MinIO 站点复制（分钟级）；Kafka MirrorMaker2 异步镜像 | 不阻塞主链路，容忍秒级滞后 | 最终一致（RPO ≤ 15 min） |
| **对象存储跨域** | MinIO site replication（双 Region） | 资产就近读取 + 异地副本 | 分钟级（RPO ≤ 5 min） |

**复制滞后监控阈值**：

| 组件 | 复制延迟指标 | WARN | CRITICAL |
|------|--------------|------|----------|
| PostgreSQL | `pg_replication_lag` | > 5 min | > 15 min（逼近 RPO） |
| Kafka MirrorMaker | `kafka_replicator_lag` | > 5 min | > 15 min |
| MinIO | `minio_site_replication_lag` | > 3 min | > 5 min |

### 5.3 恢复演练

| 演练类型 | 频率 | 范围 | 通过标准 |
|----------|------|------|----------|
| **单组件恢复演练** | 每月 | 随机抽取一个中间件执行备份恢复 | 恢复成功 + 数据校验通过 |
| **PITR 时点恢复演练** | 每月 | 从 WAL 归档恢复至任意时点 | 时点数据与快照一致 |
| **季度 DR 演练** | 每季度 | 全链路主备切换 + 数据接管（Section 6.3） | 达到 Section 4.2 目标 RTO/RPO |
| **年度故障注入演练** | 每年 | 真实故障注入（杀 AZ / 杀机房，Integration-And-Contract-Testing §4） | 全场景通过 |

---

## 6. 故障切换机制

### 6.1 探测与切换流程

故障探测由 Prometheus 告警（Prometheus-Grafana-Metrics §5）驱动，按三级故障模型决策：

| 故障级别 | 探测信号 | 判定依据 | 决策动作 | 决策者 |
|----------|----------|----------|----------|--------|
| **AZ 故障** | NodeNotReady / PrometheusTargetDown | 同 AZ ≥2 节点 NotReady 持续 5 min，或该 AZ 错误率 > 50% | 摘除故障 AZ，跨 AZ 切换（自动） | 值班 SRE + DBA |
| **机房故障** | 主集群全 AZ 不可用 | 主集群错误率 > 50% 持续 10 min，P99 > 2s | 启动 dr 接管 runbook（6.2） | DR 指挥官 |
| **区域故障** | 主备双集群不可用 / 网络分区 | 主备均不可达持续 15 min | 备份恢复 + 降级模式（Section 8） | 应急指挥组 |

```
[Prometheus 告警触发] → [判定级别 L1-L5（4.2）]
        ├── L1/L2 → K8s 自动自愈（PDB + 拓扑分布）→ 监控确认恢复
        └── L3/L4/L5 → 人工编排 runbook（6.2）
                      → LB 摘除 → 中间件主从提升 → dr 接管/备份恢复
                      → 验证清单全绿 → 对外通知 → 复盘
```

### 6.2 切换编排 runbook

**切换顺序（L3 AZ 故障示例）**：

| 步骤 | 动作 | 耗时预算 | 责任人 |
|------|------|----------|--------|
| 1 | 冻结变更：暂停发布、暂停 HPA 临时调参 | 立即 | 值班负责人 |
| 2 | 确认故障范围，判定级别（6.1） | ≤ 5 min | DR 指挥官 |
| 3 | LB 摘除故障 AZ 子网，流量切至存活 AZ | ≤ 2 min | SRE |
| 4 | 中间件主从提升：PG promote / Redis 哨兵 / ES 分片分配 | ≤ 10 min | DBA |
| 5 | 核心链路验证（登录 → 姿势 → 同步 → 交易） | ≤ 5 min | 值班 SRE |
| 6 | 对外通知 + 状态页更新 | 并行 | 值班负责人 |
| 7 | 记录时间线，输出事故复盘 | 恢复后 | 全员 |

**切换验证清单**：

| 序号 | 验证项 | 方法 | 通过标准 |
|------|--------|------|----------|
| 1 | 登录 / 注册 | API 冒烟 | 成功且 P99 < 500ms |
| 2 | 姿势列表 / 搜索 | 冒烟 | 返回正常（ES 可用或降级） |
| 3 | 数据完整性 | 行数比对 + checksum | 主备一致 |
| 4 | RPO 校验 | 最后写入时间差 | ≤ 目标 RPO（4.1） |
| 5 | WebSocket 同步 | 建连 + 心跳 | 建连成功，掉线 < 0.1% |
| 6 | 告警收敛 | 检查 Alertmanager | 无持续 critical |

**回切策略**：① 主集群恢复后 dr 侧承接 24h 观察期，增量数据回灌主集群；② 回灌确认无冲突；③ 按 10% → 50% → 100% 灰度切回，每档验证 P99 与错误率；④ 任一步骤未通过立即回退至 dr 侧。

### 6.3 演练计划

**季度 DR 演练**（Q1–Q4）为强制例行项，覆盖 L3/L4 场景：

| 季度 | 演练场景 | 演练内容 |
|------|----------|----------|
| Q1 | AZ 故障 | 模拟单 AZ 宕机，验证跨 AZ 自动切换与中间件主从提升 |
| Q2 | 机房故障 | 模拟主集群整体不可用，执行 dr 接管 runbook（6.2 全流程） |
| Q3 | 数据恢复 | PITR 时点恢复 + 全量备份恢复演练（5.3） |
| Q4 | 区域故障 + 回切 | 主备切换 + 数据回灌 + 灰度回切全链路 |

**通过标准**：实际恢复时间 ≤ Section 4.2 目标 RTO；演练暴露问题 30 天内闭环（runbook 修订 / 自动化补强 / 拓扑调整）；结果归档至事故复盘库。

---

## 7. 组件级容灾

各数据中间件的容灾机制与故障恢复步骤（资源与副本布局见 Deployment §5.1）：

### 7.1 PostgreSQL 16（主从 + WAL）

| 项 | 配置 |
|----|------|
| 复制 | 主从同步复制（跨 AZ），`synchronous_commit=on`，`synchronous_standby_names` 指定 ≥1 同步从 |
| 归档 | `archive_command` 持续归档 WAL 至 `obs-csi`（5.1） |
| 备份 | 每日全量 + 每小时增量 + PITR（5.1） |

**恢复步骤**：① 确认主库不可恢复 → ② 在同步从库 `pg_ctl promote`（或 Patroni 自动提升）→ ③ 应用连接串切换 → ④ 校验 `pg_replication_lag` 与数据完整性 → ⑤ 失败时从全量 + WAL 做 PITR 恢复。

### 7.2 Redis 7.2（哨兵 + AOF）

| 项 | 配置 |
|----|------|
| 高可用 | 主 1 + 从 2，哨兵 3 节点仲裁，`quorum=2` |
| 持久化 | `appendonly yes`，`maxmemory 1gb`（Deployment §5.2） |
| 容灾 | AOF 每日备份至对象存储，跨 AZ 主从 |

**恢复步骤**：① 哨兵探测主库失联 → ② 自动提升从库为主 → ③ 应用经哨兵发现新主（无需改连接串）→ ④ 主库恢复后自动回归从角色 → ⑤ 全挂时从 AOF 备份恢复重建主从。

### 7.3 Kafka 3.6（多副本 ISR）

| 项 | 配置 |
|----|------|
| 副本 | 3 broker，`replication.factor=3`，`min.insync.replicas=2` |
| 分区 | 分区 leader 与 follower 分布 3 AZ（`rack` 感知） |
| 跨域 | MirrorMaker2 异步镜像至 dr（5.2） |

**恢复步骤**：① 控制器检测 broker 失联 → ② ISR 收缩，自动选举分区 leader → ③ 新 leader 接管读写（Producer `acks=all` 保底）→ ④ broker 恢复后重新加入 ISR → ⑤ 数据丢失时从镜像/副本补齐。

### 7.4 Elasticsearch 8.10（跨 AZ 分片）

| 项 | 配置 |
|----|------|
| 分片 | `number_of_replicas=1`，主/副本分片强制不共 AZ |
| 数据 | 3 数据节点，索引快照每日备份 |
| 恢复 | 分片自动重分配 + 快照恢复 |

**恢复步骤**：① 节点失联后 ES 自动把副本提升为主分片 → ② 触发分片重分配 → ③ 检查 `cluster.status` 恢复 `green` → ④ 全部损坏时从索引快照恢复。

### 7.5 MinIO（erasure coding + 站点复制）

| 项 | 配置 |
|----|------|
| 冗余 | 4 节点分布式，erasure coding 容忍多数节点损坏 |
| 跨域 | site replication 双 Region，分钟级同步（5.2） |
| 容量 | 85% 触发扩容评估（Pose-Library-Storage-Scalability §4） |

**恢复步骤**：① 单节点失联后 EC 自动重建缺失分片 → ② 节点恢复后自动回填 → ③ 站点故障时读流量切至异地区域副本 → ④ 一致性校验（`mc admin replicate`）。

### 7.6 ClickHouse（ReplicatedMergeTree）

| 项 | 配置 |
|----|------|
| 副本 | 2 节点 Replicated，`ReplicatedMergeTree` 引擎 |
| 元数据 | ZooKeeper/Keeper 协调副本（部署于 data 池） |
| 备份 | 分区 `BACKUP` 到对象存储 |

**恢复步骤**：① 单副本失联后其余副本继续查询 → ② 副本恢复后自动补齐分区数据 → ③ 双副本全挂时从分区备份恢复 → ④ 校验副本同步状态。

---

## 8. 降级与降流

故障期间按优先级保障核心链路，非核心能力主动降级。策略与超时/重试/熔断（Timeout-Retry-CircuitBreaker §3.1 / §4.2）及网关限流（Cloud-Backend-Microservices §2.1）联动：

| 故障场景 | 降级策略 | 具体动作 | 联动机制 |
|----------|----------|----------|----------|
| **数据库不可用** | 只读模式 | 写接口返回明确降级码；读走 Redis / 本地缓存兜底 | 熔断写链路，读走降级路径 |
| **云端不可达（网络/区域故障）** | 离线包优先 | 客户端切至本地姿势包，训练记录本地缓存后同步 | 超时 + 退避重试 |
| **流量过载 / 容量不足** | 限流 | 网关全局限流 10000 req/min + 每用户 100 req/min，超限 429 | 令牌桶限流 |
| **下游服务故障** | 熔断 | Resilience4j 断路器，失败率 > 50% 打开 30s | 熔断 + 降级响应 |
| **搜索（ES）不可用** | 查询降级 | 全文搜索降级为 PG 过滤 / 标签过滤 + 缓存 | 熔断 ES 调用 |
| **分析与报表不可用** | 延迟聚合 | 训练事件入 Kafka 暂存，ClickHouse 恢复后消费补齐 | 消费滞后告警 |
| **通知不可用** | 丢弃非关键推送 | 推送降级为静默，邮件转次日批处理 | 熔断 + 重试上限 |

**降级优先级**（由高到低）：① 登录/认证 → ② 姿势浏览与离线包 → ③ 训练记录同步 → ④ 交易与提现 → ⑤ 分析与通知。

> **约束**：每次降级/熔断/限流产生 `smartpose_degraded_total` 指标与 WARN 日志（Structured-Logging-Format §4），确保故障恢复后能还原，且降级期间错误率不静默吞掉。

---

## 9. 监控与告警

### 9.1 DR 就绪度指标

| 指标 | PromQL（示意） | 告警阈值 | severity |
|------|----------------|----------|----------|
| **备份成功率** | `sum(smartpose_backup_status{result="success"}) / count(smartpose_backup_status)` | 周粒度 < 99.5% | warning |
| **备份超期** | `time() - max by (job) (smartpose_backup_timestamp)` | 全量 > 26h | critical |
| **PG 复制延迟** | `max(pg_replication_lag)` | > 5 min / > 15 min | warning / critical |
| **跨域复制延迟** | `minio_site_replication_lag` / `kafka_replicator_lag` | > 3 min / > 5 min | warning / critical |
| **RPO 违约** | 复制延迟 > 目标 RPO（核心 5min / 中间件 15min） | 持续 10 min | critical |
| **快照复制失败** | `smartpose_snapshot_replication_status` | 失败 ≥ 1 次 | critical |

```yaml
      - alert: BackupAgeExceeded
        expr: time() - max by (job) (smartpose_backup_timestamp) > 26 * 3600
        for: 1h
        labels:
          severity: critical
        annotations:
          summary: "全量备份超期（{{ $labels.job }}）"
          description: "最近全量备份已超 26 小时未成功，RPO 承诺可能失效，请立即检查备份 CronJob。"
```

### 9.2 可用性 SLO 看板

可用性 SLO 与错误预算由 Prometheus-Grafana-Metrics §8 统一治理：

| SLO | 目标 | 度量窗口 | 燃烧率告警 |
|-----|------|----------|------------|
| **系统可用性** | ≥ 99.9%（错误率 ≤ 0.1%） | 滚动 30 天 | 14.4×/5m、6×/1h critical；3× warning；1× info |
| **云 API P99** | < 500ms | 滚动 30 天 | 触发 HighP99Latency（Prometheus-Grafana-Metrics §5.2） |
| **RTO 达成率** | 演练/故障实际 RTO ≤ 目标 | 按事件 | 超 RTO 记录为 critical 事故 |

**看板布局**：Grafana 新增"**DR 就绪度**"面板组（备份成功率、复制延迟、RPO 违约、SLO 燃烧率），与既有"服务总览 / 中间件总览"面板并列（Prometheus-Grafana-Metrics §6.1），供值班一屏评估容灾健康度。**告警路由**：DR critical 告警复用 Alertmanager `pager-critical`（企业微信 + 邮件，Prometheus-Grafana-Metrics §7.1）；RPO 违约与备份超期走页面告警，复制延迟 WARN 走 slack-warning。

---

## 10. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 容灾与多可用区部署的权威规范，集群规模与节点池请参考 [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) Section 2.1（环境划分）与 Section 9.1（节点池规划），Pod 调度约束参考 Section 8（Pod 调度与高可用），可用性目标参考 [Vision-and-Business-Goals](../01-PROD/Vision-and-Business-Goals.md) Section 9.3（技术健康指标），SLO 与错误预算参考 [Prometheus-Grafana-Metrics](../04-OPER/Prometheus-Grafana-Metrics.md) Section 8（SLO 与错误预算），自动扩缩容联动参考 [HPA-AutoScaling-Policy](../04-OPER/HPA-AutoScaling-Policy.md) Section 6（与 Cluster Autoscaler 联动），超时重试与熔断参考 [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) Section 3.1（下载超时配置）与 Section 4.2（重试策略），API 延迟目标参考 [Cloud-API-P99-Latency-SLA](./Cloud-API-P99-Latency-SLA.md) Section 3.1（各API延迟目标），故障注入测试参考 [Integration-And-Contract-Testing](../05-QUAL/Integration-And-Contract-Testing.md) Section 4（故障注入测试），存储容量演进参考 [Pose-Library-Storage-Scalability](./Pose-Library-Storage-Scalability.md) Section 4（容量演进）。*
