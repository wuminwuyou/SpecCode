# SmartPose - 运维与部署：部署架构与资源限制

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2 (微服务详细设计), Section 5 (部署与扩展策略)
- [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) — Section 3.4 (部署与运维选型)
- [HPA-AutoScaling-Policy](./HPA-AutoScaling-Policy.md) — Section 2 (HPA 配置), Section 4 (扩缩容规则)
- [Memory-And-GC-Tuning](./Memory-And-GC-Tuning.md) — Section 3.1 (JVM堆内存配置), Section 4.2 (GC调优策略)
- [Container-Image-Build-Standards](./Container-Image-Build-Standards.md) — Section 3 (镜像构建规范), Section 5 (镜像安全)
- [Prometheus-Grafana-Metrics](./Prometheus-Grafana-Metrics.md) — Section 5.1 (资源告警规则)
- [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) — Section 3.1 (多AZ部署), Section 4.2 (故障恢复时间目标)
- [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) — Section 4 (测试场景设计)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端的部署架构、Kubernetes 资源请求/限制模型与容量规划标准，确保：
- 所有微服务在生产环境获得可预期、可管理的资源配额
- 资源过度配置与资源匮乏风险得到平衡
- 多租户（按环境）隔离清晰，权限边界明确
- 部署模型可支撑 HPA 自动扩缩容、多 AZ 容灾与容量演进

### 1.2 部署架构定位

云端后端采用 **Kubernetes 1.28+** 作为统一容器编排平台（Cloud-Backend-Stack-Selection Section 3.4），
全部 8 个业务微服务、5 类数据中间件与可观测性组件均以 Kubernetes 原生工作负载形态部署。

### 1.3 核心原则

| 原则 | 说明 |
|------|------|
| **请求/限制分离** | `requests` 用于调度与容量规划，`limits` 用于运行时上限；限制禁止等于请求值（避免 CPU 节流敏感） |
| **服务级配额** | 每个微服务在所属命名空间内拥有独立 ResourceQuota，防止资源争抢 |
| **无状态优先** | 业务微服务全部无状态，有状态组件（数据库/缓存/搜索）通过 StatefulSet + 独立节点池部署 |
| **限制即契约** | `limits` 是资源消耗的权威上限，JVM 堆、连接池等应用层配置必须与之匹配（Memory-And-GC-Tuning Section 3.1） |
| **预留缓冲** | 每个节点的资源分配率上限 85%，为 kubelet 系统组件与偶发突发保留余量 |

---

## 2. 部署环境与命名空间

### 2.1 环境划分

| 环境 | 用途 | 集群规模 | 数据 | 访问控制 |
|------|------|----------|------|----------|
| **dev** | 功能开发与联调 | 单集群，3 节点 (4vCPU/8Gi) | 脱敏模拟数据 | 开发团队 |
| **staging** | 集成测试、预发布、压测 | 单集群，6 节点 (8vCPU/16Gi) | 模拟 + 脱敏生产副本 | QA / 运维 |
| **prod** | 生产服务 | 多 AZ 集群，≥ 12 节点 | 生产数据 | 运维 + 审计 |
| **dr** | 容灾备用（热备） | 异地集群，≥ 6 节点 | 异步复制生产数据 | 仅 DR 演练 |

### 2.2 命名空间规划

| 命名空间 | 承载组件 | 网络策略 |
|----------|----------|----------|
| `smartpose-gateway` | API Gateway, Ingress-NGINX | 仅允许公网 → 80/443；对外 |
| `smartpose-core` | Auth / User / Pose / Market / Sync / Analytics / Notification 服务 | 仅允许集群内部 + 网关转发 |
| `smartpose-data` | PostgreSQL, Redis, Kafka, Elasticsearch, MinIO, ClickHouse | 仅允许 core 命名空间访问（按端口白名单） |
| `smartpose-observability` | Prometheus, Grafana, Loki, Jaeger, Alertmanager | 仅允许集群内拉取 + 运维跳板机 |
| `smartpose-cicd` | GitLab Runner, 镜像构建产物 | 仅 CI 内网 |

**命名规范**：Deployment 名 `{service-name}`（如 `auth-service`），容器名 `{service-name}-container`，
Label 统一 `app.kubernetes.io/name={service-name}`，`app.kubernetes.io/part-of=smartpose`。

### 2.3 环境差异矩阵

| 配置项 | dev | staging | prod |
|--------|-----|---------|------|
| 副本数 | 1 | 2 | 见 Section 4.1 总表 |
| HPA | 关闭 | 开启（下限=2） | 开启 |
| 镜像 Tag | `dev-{commit}` | `staging-{commit}` | `release-{version}` |
| 就绪/存活探针 | 精简 | 完整 | 完整 + 预停止钩子 |
| 资源配额 | 宽松 | 按 80% 生产值 | 严格（权威值） |

---

## 3. Kubernetes 资源模型与 QoS

### 3.1 K8s 资源限制

| 资源 | 语义 | 配置规范 |
|------|------|----------|
| **CPU Request** | 调度保证的核数下限 | 按服务基线用量 × 1.2 设定 |
| **CPU Limit** | CPU 使用硬上限（触发 CFS 节流） | 通常 = request × 2 |
| **Memory Request** | 调度保证的内存下限 | 按 JVM 堆 + 堆外 + 元数据余量设定 |
| **Memory Limit** | 内存使用硬上限（触发 OOMKill） | 通常 = request × 1.5 ~ 2，**必须** ≥ 请求值 |
| **Ephemeral Storage** | 临时盘配额 | 默认 1Gi，日志侧写场景可达 2Gi |

**Memory 限制与 JVM 堆的关系**（Memory-And-GC-Tuning Section 3.1）：

```
容器 Memory Limit   = JVM Heap (-Xmx) + 堆外 (Direct/NIO) + 线程栈 + 元空间 + JVM 自身 + 1Gi 安全余量
                    ≈ -Xmx × 1.5 ~ 2
```

> **约束**：JVM `-Xmx` 必须 ≤ 容器 Memory Limit × 0.5，防止 GC 前 OOMKill 与外存耗尽竞态。
> 具体换算见 [Memory-And-GC-Tuning](./Memory-And-GC-Tuning.md) Section 3.1。

### 3.2 QoS 等级

| 等级 | 判定 | 适用 |
|------|------|------|
| **Guaranteed** | request == limit（CPU 与内存） | API Gateway, 数据中间件（PostgreSQL/Redis） |
| **Burstable** | request ≤ limit | 全部业务微服务 |
| **BestEffort** | 无 request/limit | 禁止使用（不适用于生产工作负载） |

### 3.3 驱逐与失效保护

| 触发源 | 阈值 | 行为 |
|--------|------|------|
| kubelet 内存驱逐 | 节点可用内存 < 100Mi 或 usage > 95% | 先驱逐 BestEffort → Burstable（超出 request）→ 保留 Guaranteed |
| kubelet 磁盘驱逐 | 节点可用盘 < 10% | 按 QoS 顺序驱逐，触发磁盘告警 |
| 节点 NotReady | ≥ 1 分钟 | Pod 自动调度到其他可用节点 |
| 本地 Pod 崩溃 | CrashLoopBackOff | 连续 3 次崩溃 → 触发 Pod 删除并告警，5 次/小时 → 页面告警 |

---

## 4. 各微服务资源配置

### 4.1 配置总表（生产权威值）

> 本表是资源限制的**唯一权威来源**。Cloud-Backend-Microservices Section 5 中的 Request 值与下表一致，limits 在此补充定义。

| 服务 | 副本 (Min) | 副本 (Max) | CPU Request | CPU Limit | Mem Request | Mem Limit | JVM `-Xmx` | QoS | HPA 启用 |
|------|-----------|-----------|-------------|-----------|-------------|-----------|-----------|-----|----------|
| **API Gateway** | 2 | 6 | 500m | 1000m | 512Mi | 1Gi | —（非 JVM 依赖项按网关实现） | Guaranteed | ✅ |
| **Auth Service** | 2 | 4 | 250m | 500m | 512Mi | 768Mi | 256m | Burstable | ✅ |
| **User Service** | 2 | 4 | 250m | 500m | 512Mi | 768Mi | 256m | Burstable | ✅ |
| **Pose Service** | 2 | 8 | 500m | 1000m | 1Gi | 1.5Gi | 512m | Burstable | ✅ |
| **Market Service** | 2 | 6 | 500m | 1000m | 1Gi | 1.5Gi | 512m | Burstable | ✅ |
| **Sync Service** | 2 | 4 | 250m | 500m | 512Mi | 768Mi | 256m | Burstable | ✅ |
| **Analytics Service** | 1 | 2 | 500m | 1000m | 1Gi | 2Gi | 1g | Burstable | ✅ |
| **Notification Service** | 1 | 3 | 250m | 500m | 256Mi | 384Mi | 128m | Burstable | ✅ |

**通用说明**：

- **CPU Limit = Request × 2**：为突发的 JVM JIT 编译、批量任务预留 2 倍节流余量。
- **Memory Limit = Request × 1.5（业务服务）**：堆外 Direct Buffer、连接池、线程栈的安全区。
- **Analytics Service** 因 ClickHouse 批量聚合与报表计算为 CPU 密集，单独配置更高的 Memory 余量（× 2）。
- **Notification Service** 为轻量 IO 服务，资源配额最小。

### 4.2 各微服务资源配置

#### API Gateway（资源敏感，Guaranteed）

| 资源项 | 值 | 说明 |
|--------|-----|------|
| 常驻连接 | 每副本 ~2000 长连接 | 网关线程模型为事件驱动，内存与连接数线性 |
| 预期 QPS/副本 | ~800 req/s | 令牌桶 + 全局限流见 Cloud-Backend-Microservices Section 2.1 |
| 内存瓶颈 | 请求体缓冲 + 路由表 | 大文件上传走流式转发，不缓冲全量 |

#### Pose / Market Service（重 IO + 缓存）

| 资源项 | 值 | 说明 |
|--------|-----|------|
| 主要消耗 | Redis 客户端连接、JPA 会话、JSON 序列化 | CPU 峰值出现在 Elasticsearch 重建索引 / 离线包打包 |
| 离线包打包 | 额外消耗 1Gi 临时盘 | 打包任务限流，单副本同时最多 2 个打包任务 |
| IO 线程池 | 20 core / 100 max | Thread-Pool-And-Async-Constraint Section 2.2 |

#### Sync Service（WebSocket 长连接）

| 资源项 | 值 | 说明 |
|--------|-----|------|
| WebSocket 连接 | 每副本 ≤ 1000 长连接 | 超限时触发 HPA 扩容 |
| 心跳保活 | 30s / 连接 | 见 Edge-Cloud-Protocol-Specs Section 6.4 |
| 内存占用 | 连接会话 + 增量缓存 | 128Mi 基线，上限 768Mi |

---

## 5. 数据存储资源配置

> 有状态组件使用 StatefulSet，独立于业务节点池部署；具体磁盘与存储类见 Section 9。

### 5.1 数据库与中间件总表

| 组件 | 部署形态 | 副本 | CPU Request/Limit | Mem Request/Limit | 磁盘 | 存储类 |
|------|----------|------|-------------------|-------------------|------|--------|
| **PostgreSQL (业务库 ×6)** | StatefulSet | 主 1 + 从 1 | 1000m/2000m | 2Gi/4Gi | 主 100Gi / 从 100Gi | `ssd-gp3` |
| **Redis (缓存)** | StatefulSet | 主 1 + 从 2 | 500m/1000m | 1Gi/2Gi | 20Gi | `ssd-gp3` |
| **Kafka (消息)** | StatefulSet (Strimzi) | 3 broker | 1000m/2000m | 2Gi/4Gi | 每 broker 200Gi | `ssd-gp3` |
| **Elasticsearch** | StatefulSet | 3 数据节点 | 1000m/2000m | 2Gi/4Gi | 每节点 100Gi | `ssd-gp3` |
| **MinIO (对象存储)** | StatefulSet | 4 节点 (分布式) | 500m/1000m | 1Gi/2Gi | 每节点 500Gi | `hdd-gp3`（低频） |
| **ClickHouse** | StatefulSet | 2 节点 (Replicated) | 1000m/2000m | 2Gi/4Gi | 每节点 300Gi | `ssd-gp3` |

### 5.2 中间件内存配置约束

| 组件 | 内存限制规则 |
|------|--------------|
| **Elasticsearch** | `ES_JAVA_OPTS="-Xms2g -Xmx2g"`，必须 ≤ Mem Limit × 0.5；`bootstrap.memory_lock: true` |
| **Kafka** | `KAFKA_HEAP_OPTS="-Xmx1g"`，页缓存依赖 OS 可用内存，Mem Limit 预留 ≥ 50% 给页缓存 |
| **Redis** | `maxmemory 1gb` + `maxmemory-policy allkeys-lru`，禁用 swap |
| **PostgreSQL** | `shared_buffers=512MB`（约 Mem Limit 25%），`effective_cache_size=1.5GB` |

---

## 6. 基础设施组件资源

| 组件 | 部署形态 | 资源请求/限制 | 说明 |
|------|----------|---------------|------|
| **Ingress-NGINX** | DaemonSet | 250m/500m, 256Mi/512Mi | 承载公网入口，绑定专用 LB |
| **Prometheus** | StatefulSet | 500m/1000m, 2Gi/4Gi | 数据保留 30 天，块存储 |
| **Grafana** | Deployment | 250m/500m, 256Mi/512Mi | 单副本 + 持久化 10Gi |
| **Loki** | StatefulSet | 500m/1000m, 1Gi/2Gi | 日志保留 14 天 |
| **Jaeger** | StatefulSet | 250m/500m, 512Mi/1Gi | 采样率 10%，存储 30Gi |
| **Alertmanager** | Deployment | 100m/200m, 128Mi/256Mi | 高可用 2 副本 |
| **GitLab Runner** | Deployment | 500m/2000m, 1Gi/2Gi | 按需扩缩容，构建高 CPU |

---

## 7. 容量规划

### 7.1 规划模型

```
目标节点资源分配率 = 业务峰值需求 × 1.25（25% 突发余量）÷ 节点容量
规划基准：
  - 日常峰值 QPS（全网关）    : 8,000 req/s
  - 双 11 / 新品季峰值放大     : × 3
  - 目标最大分配率（CPU）      : 70%（预留 30% 给系统组件与 kubelet）
  - 目标最大分配率（内存）     : 80%（预留 20% 防 OOM 抖动）
```

### 7.2 峰值容量测算（Pose Service 示例）

| 输入 | 值 |
|------|-----|
| 峰值 QPS（全集群） | 24,000 req/s |
| 单副本处理能力 | ~2,000 req/s（P95 < 100ms） |
| 需要副本数 | 24,000 / 2,000 ≈ 12 |
| HPA Max 限制 | 8 |
| 结论 | 触发限流保护（网关 10000 req/min 全局限流），容量不足时通过 HPA 扩展上限审批 |

### 7.3 容量演进流程

| 阶段 | 触发条件 | 动作 |
|------|----------|------|
| **日常监控** | 峰值分配率 > 60% | 观察，准备扩容 |
| **扩容预警** | 峰值分配率 > 70% 持续 15 分钟 | 评估节点池扩容，24h 内完成 |
| **紧急扩容** | 任一服务 HPA 达到 Max 且错误率上升 | 立即扩容节点池，临时提升 Max 副本数 |
| **回缩治理** | 分配率 < 40% 持续 7 天 | 降配节点池，回收资源 |

---

## 8. Pod 调度与高可用

### 8.1 调度约束

| 约束 | 配置 | 目的 |
|------|------|------|
| **拓扑分布** | `topologySpreadConstraints`，maxSkew=1，跨 zone 打散 | 故障域隔离，配合多 AZ |
| **反亲和** | `podAntiAffinity preferredDuringScheduling`（同服务不共节点） | 避免单点 |
| **节点选择** | 业务 → `nodegroup=app`；数据库 → `nodegroup=data`；观测 → `nodegroup=obs` | 资源隔离 |
| **污点容忍** | 专用节点池打污点，仅匹配服务容忍 | 防止混部 |

### 8.2 PodDisruptionBudget

| 服务 | minAvailable |
|------|--------------|
| API Gateway / Auth / User / Market / Sync | 50% |
| Pose Service | 50%（≥ 2 副本） |
| Analytics / Notification | 1 |
| 数据中间件 | 按 StatefulSet 规则（主库禁止自愿驱逐） |

### 8.3 生命周期与探针

| 探针 | 路径 | 参数 | 用途 |
|------|------|------|------|
| **Startup** | `/actuator/health/readiness` | 60s 间隔, failure=30 | 慢启动（JVM ~30s）避免误杀 |
| **Liveness** | `/actuator/health/liveness` | 10s 间隔, failure=3 | 进程存活 |
| **Readiness** | `/actuator/health/readiness` | 10s 间隔, failure=3 | 流量接入 |
| **preStop** | — | sleep 10s + 优雅停机 | 完成在途请求与 WebSocket 摘除 |

---

## 9. 节点池与存储类

### 9.1 节点池规划

| 节点池 | 实例规格 | 数量（prod 初始） | 承载 | 污点 |
|--------|----------|-------------------|------|------|
| `app` | 8vCPU / 16Gi | 6 | 全部业务微服务 + 网关 | 无 |
| `data` | 8vCPU / 32Gi | 4 | PostgreSQL, Redis, Kafka, ES, ClickHouse | `dedicated=data:NoSchedule` |
| `storage` | 4vCPU / 8Gi | 2 | MinIO 对象存储 | `dedicated=storage:NoSchedule` |
| `obs` | 4vCPU / 8Gi | 1 | Prometheus, Grafana, Loki, Jaeger | `dedicated=obs:NoSchedule` |
| `system` | 4vCPU / 8Gi | 1 | Ingress, 集群系统组件 | 系统保留 |

### 9.2 存储类定义

| 存储类 | 类型 | 性能 | 适用 |
|--------|------|------|------|
| `ssd-gp3` | SSD gp3 | 基线 3000 IOPS, 可突增 16000 | PostgreSQL, Redis, ES, ClickHouse, Kafka |
| `hdd-gp3` | HDD 冷数据 | 低成本 | MinIO 对象存储（低频） |
| `obs-csi` | 对象存储 CSI | 无限容量 | 备份、日志归档 |

### 9.3 持久卷策略

- **数据库 PVC**：静态预留，禁止自动扩容引发 IO 抖动；扩容走"计划内维护窗口"。
- **MinIO**：按 85% 用量触发扩容评估（Pose-Library-Storage-Scalability Section 4）。
- **备份卷**：每日快照 + 异地复制，见 Disaster-Recovery-And-MultiAZ Section 5。

---

## 10. 资源配额与治理

### 10.1 ResourceQuota（smartpose-core 示例）

```yaml
apiVersion: v1
kind: ResourceQuota
metadata:
  name: smartpose-core-quota
  namespace: smartpose-core
spec:
  hard:
    requests.cpu: "12"
    requests.memory: "16Gi"
    limits.cpu: "24"
    limits.memory: "32Gi"
    pods: "64"
    persistentvolumeclaims: "12"
```

### 10.2 LimitRange

```yaml
apiVersion: v1
kind: LimitRange
metadata:
  name: smartpose-core-limits
  namespace: smartpose-core
spec:
  limits:
    - default:
        cpu: 1000m
        memory: 1.5Gi
      defaultRequest:
        cpu: 250m
        memory: 512Mi
      type: Container
```

### 10.3 治理制度

| 制度 | 规则 |
|------|------|
| **变更审批** | 资源限制调整必须经运维评审，进入部署流水线（代码评审 + staging 验证） |
| **版本管理** | 资源定义随 Chart 版本化，GitOps 管理（Helm + Argo CD） |
| **审计** | 资源配额变更、节点池变更、存储类变更记录审计日志 |
| **成本归属** | 按命名空间 × 服务打标，月粒度成本报表 |

---

## 11. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Operations Team |

---

*本文档是 SmartPose 云端后端部署架构与资源限制的权威定义，微服务架构请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 5（部署与扩展策略），自动扩缩容请参考 [HPA-AutoScaling-Policy](./HPA-AutoScaling-Policy.md) Section 2（HPA 配置），JVM 调优请参考 [Memory-And-GC-Tuning](./Memory-And-GC-Tuning.md) Section 3.1（JVM堆内存配置），镜像构建请参考 [Container-Image-Build-Standards](./Container-Image-Build-Standards.md) Section 3（镜像构建规范），资源告警请参考 [Prometheus-Grafana-Metrics](./Prometheus-Grafana-Metrics.md) Section 5.1（资源告警规则），容灾设计请参考 [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) Section 3.1（多AZ部署）。*
