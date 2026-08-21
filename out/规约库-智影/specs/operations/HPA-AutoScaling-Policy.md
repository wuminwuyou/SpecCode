# SmartPose - 运维与部署：HPA 自动扩缩容策略

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) — Section 4.1 (配置总表), Section 7 (容量规划), Section 8 (Pod 调度)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2.1 (网关限流), Section 5 (部署与扩展策略)
- [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) — Section 6 (可观测性)
- [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) — Section 3.4 (部署与运维选型)
- [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) — Section 4 (测试场景设计)
- [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) — Section 3.1 (各API延迟目标)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端全部 8 个 Spring Boot 微服务在 **Kubernetes 1.28+**（Cloud-Backend-Stack-Selection Section 3.4）上的 **HorizontalPodAutoscaler（HPA，autoscaling/v2）** 自动扩缩容标准，确保：
- 扩容及时，支撑云 API P99 < 500ms、系统可用性 ≥ 99.9%（Cloud-API-P99-Latency-SLA Section 3.1）
- 缩容平稳，杜绝副本抖动与资源浪费
- 副本上限受控，与生产权威资源表（Deployment-And-Resource-Limits Section 4.1）严格一致
- 与 Cluster Autoscaler、WebSocket 长连接、压测验证联动闭环

### 1.2 扩缩容设计原则

| 原则 | 说明 |
|------|------|
| **先水平后垂直** | 业务微服务一律优先水平扩缩容（HPA 增减副本），垂直扩容（调整 requests/limits）仅经容量评审窗口执行 |
| **指标驱动** | 所有扩缩容决策由指标驱动，禁止人工定时扩容；CPU 为通用基准，QPS/连接数/延迟为业务信号 |
| **避免抖动** | 通过稳定窗口、冷却期、behavior 限速与 minReplicas 保底，抑制指标毛刺引发的振荡 |
| **有界扩缩容** | `minReplicas`/`maxReplicas` 以 Deployment-And-Resource-Limits §4.1 为唯一权威来源，变更须走变更审批 |
| **与应用契约对齐** | JVM `-Xmx`、连接池、线程池与容器资源匹配（Thread-Pool-And-Async-Constraint Section 6），扩缩容不破坏线程/连接上限 |
| **可观测** | 每次扩缩容决策产生事件与指标，纳入 Prometheus + Grafana 审计 |

### 1.3 适用边界

- 本文档覆盖 **8 个业务微服务** 的 Deployment 级 HPA。
- 有状态中间件（PostgreSQL / Redis / Kafka / Elasticsearch / MinIO / ClickHouse）**禁止**启用 HPA，扩缩容走 StatefulSet 计划内维护（Deployment-And-Resource-Limits Section 5, 9.3）。

---

## 2. HPA 配置

### 2.1 API 与部署约束

| 项 | 约定 |
|----|------|
| API 版本 | `autoscaling/v2`（K8s 1.23+ 稳定版，本项目 K8s 1.28+） |
| 采集组件 | `metrics-server`（CPU/内存资源指标）+ `prometheus-adapter`（自定义指标，见 Section 3） |
| 目标对象 | Deployment，命名 `{service-name}-hpa`，命名空间与所属服务一致 |
| 调度对齐 | HPA 扩出的副本继承 Deployment §8.1 拓扑分布与反亲和约束，跨 zone 打散 |
| 探针联动 | 就绪探针就绪后才计入流量，避免扩容后瞬时拉高 P99（Deployment §8.3） |

### 2.2 各服务 HPA 边界（生产权威值）

> 下表 **minReplicas / maxReplicas 与 Deployment-And-Resource-Limits §4.1 完全一致**，任何偏差需先更新 §4.1 再同步本文档。

| 服务 | 命名空间 | min | max | CPU Request/Limit | Mem Request/Limit | QoS |
|------|----------|-----|-----|-------------------|-------------------|-----|
| **API Gateway** | smartpose-gateway | 2 | 6 | 500m/1000m | 512Mi/1Gi | Guaranteed |
| **Auth Service** | smartpose-core | 2 | 4 | 250m/500m | 512Mi/768Mi | Burstable |
| **User Service** | smartpose-core | 2 | 4 | 250m/500m | 512Mi/768Mi | Burstable |
| **Pose Service** | smartpose-core | 2 | 8 | 500m/1000m | 1Gi/1.5Gi | Burstable |
| **Market Service** | smartpose-core | 2 | 6 | 500m/1000m | 1Gi/1.5Gi | Burstable |
| **Sync Service** | smartpose-core | 2 | 4 | 250m/500m | 512Mi/768Mi | Burstable |
| **Analytics Service** | smartpose-core | 1 | 2 | 500m/1000m | 1Gi/2Gi | Burstable |
| **Notification Service** | smartpose-core | 1 | 3 | 250m/500m | 256Mi/384Mi | Burstable |

**通用约定**：
- **CPU 利用率以 `requests` 为基准**：500m request 利用率 60% 即实际消耗 300m CPU。
- **内存不设 `averageUtilization` 缩容信号**（内存无法主动回收，缩容将 OOM），仅作为扩容补充信号。
- **staging 环境** min=2 且 HPA 开启（Deployment §2.3），dev 环境 HPA 关闭。

### 2.3 支持的指标类型

| 指标类型 | 来源 | 语义 | 目标类型 |
|----------|------|------|----------|
| `Resource` (cpu) | metrics-server | 平均 CPU 利用率（相对 request） | `Utilization` |
| `Resource` (memory) | metrics-server | 平均内存利用率（相对 request） | `Utilization` |
| `Pods` (QPS) | prometheus-adapter | 每副本 QPS 平均值 | `AverageValue` |
| `Pods` (WebSocket 连接数) | prometheus-adapter | 每副本连接数平均值 | `AverageValue` |
| `Pods` (P99 延迟) | prometheus-adapter | 每副本 P99 延迟（ms） | `AverageValue` |
| `Object` (消费滞后) | prometheus-adapter | 集群级 Kafka 消费滞后 | `Value`（可选） |

---

## 3. 指标与扩缩容信号

### 3.1 采集链路

```
┌─────────────┐  /metrics   ┌───────────────┐  HPA query   ┌───────────────┐
│ Spring Boot  ├───────────▶│  Prometheus   │◀────────────▶│ HPA Controller│
│ (Micrometer) │            │  (adapter)    │              └───────┬───────┘
└─────────────┘             └───────┬───────┘                      │ desired replicas
                                    │ custom.metrics.k8s.io        ▼
┌─────────────┐  /metrics   ┌───────▼───────┐   (kubelet)   ┌───────────────┐
│ kubelet     ├───────────▶│ metrics-server │◀─────────────▶│   Deployment  │
│ (cAdvisor)  │            └───────────────┘                └───────────────┘
└─────────────┘
```

- **CPU/内存**：metrics-server 自 kubelet cAdvisor 采集，HPA 以 60s 周期（`--horizontal-pod-autoscaler-sync-period=30s` 默认 15s，本项目按 60s 评估）读取最近 2 个窗口的均值。
- **自定义指标**：Micrometer 暴露业务指标 → Prometheus 抓取（30s 间隔）→ prometheus-adapter 通过 `custom.metrics.k8s.io` 聚合为按副本平均值。

### 3.2 指标公式与计算窗口

| 指标 | 公式（PromQL） | 计算窗口 | 目标值参考 |
|------|----------------|----------|-----------|
| **CPU 利用率** | `sum(rate(container_cpu_usage_seconds_total{container!="POD"}[2m])) / requests` | 2m 滑动 | 60% |
| **QPS** | `sum(rate(http_server_requests_seconds_count{application="$service"}[2m]))` | 2m 滑动 | API GW 800 / Pose 2000 req·s⁻¹·副本 |
| **P99 延迟** | `histogram_quantile(0.99, sum(rate(http_server_requests_seconds_bucket[2m])) by (le))` | 2m 滑动 | > 450ms 触发扩容 |
| **WebSocket 连接数** | `sum(smartpose_ws_connections{application="sync-service"})` | 实时 gauge，30s 采样 | 800 / 副本 |
| **消费滞后** | `sum(kafka_consumer_lag{application="$service"})` | 1m | > 5,000 触发扩容（Notification/Analytics） |

**缩容判断使用同一窗口**，但经 stabilizationWindowSeconds 延长确认，见 Section 4.2。

### 3.3 各服务推荐的主/辅指标

| 服务 | 主指标（必配） | 目标 | 辅助指标（可选） | 说明 |
|------|----------------|------|------------------|------|
| **API Gateway** | CPU 利用率 | 60% | QPS 800/副本、P99 450ms | 网关限流 10000 req/min 全局限流兜底（Cloud-Backend-Microservices §2.1） |
| **Auth / User** | CPU 利用率 | 60% | QPS 100/副本 | 轻量 IO 服务，CPU 已足够敏感 |
| **Pose** | CPU 利用率 | 60% | QPS 2000/副本 | 单副本能力 ~2000 req/s（Deployment §7.2），离线包打包为突发负载 |
| **Market** | CPU 利用率 | 60% | QPS 1500/副本 | 订单写入为写密集，辅以消费滞后 |
| **Sync** | WebSocket 连接数 | 800/副本 | CPU 利用率 60% | 连接数为主信号，见 Section 7 |
| **Analytics** | CPU 利用率 | 60% | 内存利用率 70%、消费滞后 | 批聚合 CPU 密集，内存上限 2Gi |
| **Notification** | CPU 利用率 | 60% | 消费滞后 5000 | 推/邮件外呼为 IO，注意限速上限 |

> **目标值设计口径**：主指标目标 = 单副本安全水线 × 0.8。例如 Pose 单副本 ~2000 req/s，取 2000 为触发目标，预留 20% 突发余量；WebSocket 单副本硬上限 1000 连接，取 800 为触发目标，扩容后立即回落至安全区间。

### 3.4 指标缺失处理

| 场景 | 行为 | 告警 |
|------|------|------|
| metrics-server 无数据 | HPA 保留上次副本数，不缩容 | CRITICAL |
| prometheus-adapter 无自定义指标 | 仅 CPU 信号生效（fallback），保持副本数 | WARN |
| 指标全缺失且 > 5 分钟 | 触发 `HPAStuck` 告警，运维介入 | CRITICAL |
| 指标波动中断 | HPA 按最近窗口值继续评估，**不因缺失而缩容** | WARN |

---

## 4. 扩缩容规则

### 4.1 scale-up（扩容）规则

- **触发**：任一已配置指标超过目标值，**连续 ≥ 3 个评估周期**（3 × 60s = 180s 确认）。
- **目标副本数**：`ceil(当前副本数 × 当前指标值 / 目标值)`，同一轮取各指标计算的**最大值**。
- **上限约束**：单步最多翻倍（`scaleUp.policies` Percent=100），全局不超过 `maxReplicas`。
- **扩到 maxReplicas 仍不足**：进入"容量不足"路径（Deployment §7.2 限流保护 + §7.3 紧急扩容审批）。

### 4.2 scale-down（缩容）规则

- **触发**：指标低于目标值且经 **stabilizationWindowSeconds: 300**（5 分钟）连续确认。
- **限速**：单步最多缩 1 个副本（`scaleDown.policies` Pods=1, periodSeconds=120）。
- **保底**：不得低于 `minReplicas`；缩容不得触发 PDB 破坏（Deployment §8.2）。
- **cooldown**：副本数变动后 300s 内不进行反向操作，抑制扩容-缩容乒乓。

### 4.3 API Gateway HPA 完整示例

```yaml
apiVersion: autoscaling/v2
kind: HorizontalPodAutoscaler
metadata:
  name: api-gateway-hpa
  namespace: smartpose-gateway
spec:
  scaleTargetRef:
    apiVersion: apps/v1
    kind: Deployment
    name: api-gateway
  minReplicas: 2          # Deployment §4.1 权威值
  maxReplicas: 6
  behavior:
    scaleUp:
      stabilizationWindowSeconds: 0     # 扩容不等待，立即响应
      selectPolicy: Max
      policies:
        - type: Percent
          value: 100                    # 单步最多翻倍（2→4→6）
          periodSeconds: 60
    scaleDown:
      stabilizationWindowSeconds: 300   # 5 分钟确认，防缩容抖动
      selectPolicy: Max
      policies:
        - type: Pods
          value: 1                      # 单步最多缩 1 副本
          periodSeconds: 120
  metrics:
    - type: Resource                    # 主指标：CPU 利用率
      resource:
        name: cpu
        target:
          type: Utilization
          averageUtilization: 60
    - type: Pods                        # 辅助指标：每副本 QPS
      pods:
        metric:
          name: http_server_requests_qps
        target:
          type: AverageValue
          averageValue: "800"           # ~800 req/s/副本（Deployment §4.2）
    - type: Pods                        # 延迟兜底：P99 逼近 SLA 触发扩容
      pods:
        metric:
          name: http_server_requests_p99_ms
        target:
          type: AverageValue
          averageValue: "450"           # 目标 P99 < 500ms（预留余量）
```

### 4.4 Pose Service HPA 完整示例

```yaml
apiVersion: autoscaling/v2
kind: HorizontalPodAutoscaler
metadata:
  name: pose-service-hpa
  namespace: smartpose-core
spec:
  scaleTargetRef:
    apiVersion: apps/v1
    kind: Deployment
    name: pose-service
  minReplicas: 2          # Deployment §4.1 权威值
  maxReplicas: 8
  behavior:
    scaleUp:
      stabilizationWindowSeconds: 0
      selectPolicy: Max
      policies:
        - type: Percent
          value: 100                    # 2→4→8，两轮内到达上限
          periodSeconds: 60
    scaleDown:
      stabilizationWindowSeconds: 300
      selectPolicy: Max
      policies:
        - type: Pods
          value: 1
          periodSeconds: 180
  metrics:
    - type: Resource
      resource:
        name: cpu
        target:
          type: Utilization
          averageUtilization: 60
    - type: Pods
      pods:
        metric:
          name: http_server_requests_qps
        target:
          type: AverageValue
          averageValue: "2000"          # 单副本 ~2000 req/s（Deployment §7.2）
```

### 4.5 behavior 参数速查

| 参数 | API GW / Pose / Market | Auth / User / Notification | Sync / Analytics |
|------|------------------------|---------------------------|------------------|
| `scaleUp.stabilizationWindowSeconds` | 0 | 0 | 0 |
| `scaleUp` 策略 | Percent=100 / 60s | Percent=100 / 60s | Percent=100 / 60s |
| `scaleDown.stabilizationWindowSeconds` | 300 | 300 | 300 |
| `scaleDown` 策略 | Pods=1 / 120s | Pods=1 / 180s | Pods=1 / 300s |
| `minReplicas` 语义 | 保底高可用副本 | 保底高可用副本 | Sync 保底 2（连接亲和） |

---

## 5. 防抖与稳定性策略

### 5.1 同步抖动（同节点耦合振荡）

反亲和（Deployment §8.1）保证同服务副本不共节点，但仍可能多个服务同节点共享 CPU。当同节点上多个服务同时触发扩容，节点 CPU 飙升 → 更多服务扩容，形成耦合振荡。

**对策**：
- 所有服务统一 60% CPU 触发线，避免相邻服务阶梯触发。
- 扩容用 `Percent=100`（激进但单步封顶），缩容用 `Pods=1`（保守）。
- 节点分配率上限 70%（Deployment §7.1）为 CA 预留触发空间，详见 Section 6。

### 5.2 指标滞后（metrics lag）

Prometheus 30s 抓取 + 2m 计算窗口 + 3 周期确认 = 扩容总延迟 ~180s。为避免滞后引发超调：
- 主指标目标值取安全水线 × 0.8（见 Section 3.3 口径），留出滞后窗口内的爬升余量。
- 扩容永不因"指标刚过线一个周期"而动作，至少 3 周期确认。
- P99 兜底指标仅用于扩容，禁止作为缩容依据（延迟无法证明容量过剩）。

### 5.3 双指标 AND / OR 策略

| 组合 | 适用 | 决策 |
|------|------|------|
| **OR（任一超线即扩）** | 扩容方向 | 任一指标连续 3 周期超线 → 扩容；取两指标期望副本数的较大者 |
| **AND（全部低于才缩）** | 缩容方向 | 所有指标连续经稳定窗口低于目标 → 才允许缩容 |
| **CPU-only 兜底** | 自定义指标故障时 | prometheus-adapter 失效时仅保留 CPU 信号，杜绝静默不扩 |

> **关键点**：扩容用 OR（宁可多扩），缩容用 AND（宁可慢缩）。这是本策略防抖的核心：只允许"过度供给"方向上的暂时偏差，不允许"供给不足"。

### 5.4 冷却与稳定窗口

- **稳定窗口**：扩容 0s（立即响应）、缩容 300s（充分确认）。
- **冷却期**：一次扩/缩动作完成后 300s 内不执行反向动作；scaleDown 单步 1 副本进一步拉长收敛时间。
- **禁止指标反复横跳**：当指标在目标值 ±10% 区间波动时，副本数保持不变（量化误差不触发动作）。

### 5.5 minReplicas 保底

- 所有生产服务保持 `minReplicas` ≥ 2（Analytics / Notification 为 1，见 §2.2），为突发流量与节点故障预留基线容量。
- 保底副本受 PDB（Deployment §8.2）保护，缩容/节点维护不越过 PDB 下限。
- 日常峰值分配率 < 40% 持续 7 天方可走回缩治理流程降配（Deployment §7.3）。

---

## 6. 与 Cluster Autoscaler 联动

### 6.1 联动流程

```
HPA 扩容决策（副本数 +1）
        │
        ▼
Deployment 创建新 Pod → 调度器寻找可调度节点
        │
   ┌────┴──────────────────────────────────┐
   │ 节点有足够剩余资源？                    │
   └────┬─────────────────────────────┬─────┘
        │ 是                           │ 否
        ▼                             ▼
   正常调度启动                    新 Pod 处于 PodPending
                                    │
                                    ▼
                        Cluster Autoscaler 扫描不可调度 Pod
                                    │
                                    ▼
                   节点池 `app`（8vCPU/16Gi）扩容 +1
                                    │
                                    ▼
                   新节点 Ready（3~5 min）→ Pod 调度成功
```

### 6.2 节点池与触发线

| 项 | 值 | 来源 |
|----|-----|------|
| 业务节点池 | `app`，8vCPU/16Gi，prod 初始 6 节点 | Deployment §9.1 |
| CPU 目标分配率 | 70%（为 CA 预留 30% 扩容空间） | Deployment §7.1 |
| CA 扩容触发 | 存在 PodPending（资源不足）即触发节点扩容 | 本策略 |
| 扩容预警线 | 节点池分配率 > 70% 持续 15 分钟 → 运维评估主动加节点 | Deployment §7.3 |
| 回缩线 | 分配率 < 40% 持续 7 天 → 回收节点 | Deployment §7.3 |

### 6.3 扩容延迟预算

| 环节 | 预算 |
|------|------|
| HPA 指标确认（3 周期） | ~180s |
| 新副本启动（镜像拉取 + JVM 启动 + 就绪探针） | ~60s |
| CA 节点扩容（若触发） | 3~5 min |
| **端到端（不触发 CA）** | **≤ 4 min** |
| **端到端（触发 CA）** | **≤ 8 min** |

> **预算含义**：扩容慢于预算即视为异常。为此 HPA 应尽量在节点有余量时提前扩容（70% 分配线为 CA 预留 30% 缓冲），避免频繁触发 CA 的分钟级延迟。

### 6.4 协作防抖

- **禁止 HPA 缩容引发 CA 缩容共振**：缩容必须经 300s 稳定窗口，且 CA 对节点空载有独立延迟（默认 10 分钟），两机制互不叠加振荡。
- **临时容量**：峰值放大场景（双 11 / 新品季 ×3，Deployment §7.1）可提前 1~2 天预扩 `app` 节点池并临时上调 `maxReplicas`（走变更审批）。
- **节点注解**：业务 Pod 标注 `cluster-autoscaler.kubernetes.io/safe-to-evict: "true"`，允许 CA 缩容时回收。

---

## 7. WebSocket 场景（Sync Service 专属策略）

### 7.1 为什么不能用 CPU 为主信号

Sync Service 为 WebSocket 长连接（每副本 ≤ 1000 连接，心跳 30s，Edge-Cloud-Protocol-Specs §6.4）。连接空闲时 CPU 极低，但连接数持续累积会耗尽文件描述符与内存会话。**CPU 无法反映连接压力，必须以连接数为主信号**。

### 7.2 Sync Service HPA 配置

```yaml
apiVersion: autoscaling/v2
kind: HorizontalPodAutoscaler
metadata:
  name: sync-service-hpa
  namespace: smartpose-core
spec:
  scaleTargetRef:
    apiVersion: apps/v1
    kind: Deployment
    name: sync-service
  minReplicas: 2          # 保底 2，WebSocket 可用性依赖
  maxReplicas: 4
  behavior:
    scaleUp:
      stabilizationWindowSeconds: 0
      selectPolicy: Max
      policies:
        - type: Percent
          value: 100
          periodSeconds: 60
    scaleDown:
      stabilizationWindowSeconds: 600   # 连接场景缩容更保守
      selectPolicy: Max
      policies:
        - type: Pods
          value: 1
          periodSeconds: 300
  metrics:
    - type: Pods                        # 主信号：每副本连接数
      pods:
        metric:
          name: smartpose_ws_connections
        target:
          type: AverageValue
          averageValue: "800"           # 硬上限 1000，留 20% 余量
    - type: Resource                    # 辅助：CPU 兜底
      resource:
        name: cpu
        target:
          type: Utilization
          averageUtilization: 60
```

### 7.3 连接排空与优雅迁移

| 机制 | 配置 | 目的 |
|------|------|------|
| **preStop 钩子** | sleep 10s + 摘除注册 + 停止接受新连接（Deployment §8.3） | 在途请求与 WebSocket 优雅下线 |
| **就绪探针** | `/actuator/health/readiness`，缩容前摘除流量 | 避免缩容切断活动连接 |
| **连接迁移** | 关闭前向客户端推送"重连指令"（同步协议），由客户端重连到存活副本 | 会话平滑迁移 |
| **指标口径** | 连接数按副本平均值计算，缩容时优先移除连接数最少的 Pod（依赖调度顺序 + 就绪摘除） | 连接分布均衡 |

> **约束**：Sync 扩容后新副本就绪前不承接流量（就绪探针保护），连接数指标随就绪副本变化，天然平滑。

---

## 8. 压测验证

### 8.1 验证场景

参照 [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) Section 4（测试场景设计）在 staging 环境执行：

| 场景 | 输入 | 预期 |
|------|------|------|
| **阶梯爬升** | QPS 以 5 分钟为阶梯线性上升 0→12,000 | CPU 过 60% 后 ~180s 内开始扩容，P99 全程 < 500ms |
| **突发尖峰** | 30s 内瞬时注入 3× 峰值 | 扩容立即触发（OR 策略 + 0 稳定窗口），限流保护兜底 |
| **长尾回落** | 高负载 30 分钟后骤降为低负载 | 缩容不早于 300s，单步 1 副本，无振荡 |
| **双指标压力** | 构造 CPU 低 / QPS 高的场景 | QPS 指标独立触发扩容（不依赖 CPU） |
| **连接数压力** | 逐批建立 WebSocket 至 1,500+ | 每副本平均 800 时触发扩容，缩容 600s 稳定窗口 |
| **指标故障注入** | 停止 prometheus-adapter 30s | HPA 保持副本数，CPU fallback 生效，告警上报 |

### 8.2 验收标准

| 维度 | 标准 |
|------|------|
| **扩容响应时间** | 指标持续超线后 180s 内出现首个扩容事件；端到端（不触发 CA）≤ 4 min 副本就绪 |
| **无超调** | 副本数收敛在 `min+1 ~ max` 区间，不越过 maxReplicas；峰值后回落不发生"砍半式"缩容 |
| **稳定性** | 稳定负载下 1 小时内扩/缩事件 ≤ 4 次；无扩容-缩容乒乓（同一副本 10 分钟内被扩又缩） |
| **SLA** | 压测全程 P99 < 500ms、错误率 < 1%，扩容过程无可用性回退（Cloud-API-P99-Latency-SLA §3.1） |
| **连接无损** | Sync 扩容/缩容全程 WebSocket 掉线率 < 0.1%，重连恢复 < 5s |

### 8.3 验证报告要求

每次压测输出：HPA 事件时间线、指标曲线（CPU/QPS/P99/连接数）、副本数变化 vs 预期曲线、超调/振荡统计、结论与调参建议。报告归档至 Load-And-Stress-Testing-Suite 对应批次。

---

## 9. 运维治理

### 9.1 扩缩容事件审计

- HPA 每次副本数变更产生 Kubernetes Event（`SuccessfulRescale` / `FailedRescale`）与审计日志，保留 30 天。
- 事件同步至 Alertmanager / 运维审计平台；变更记录 `{时间, 服务, from→to, 触发指标值, 决策者}`。
- 扩容到 `maxReplicas` 视为 WARN 事件；连续 2 次触顶且错误率上升 → CRITICAL，进入 Deployment §7.3 紧急扩容流程。

### 9.2 HPA 状态监控

| 监控项 | 指标 | 告警阈值 |
|--------|------|----------|
| 当前副本数 / maxReplicas | `hpa_replicas_current` | 当前 = max 且 CPU > 60% 持续 10 分钟 → WARN |
| 指标可观测性 | `hpa_spec_metrics` 空或缺失 | 任服务指标缺失 > 5 分钟 → CRITICAL |
| 扩缩容频率 | 扩缩事件计数 | 10 分钟内事件 > 4 → WARN（抖动） |
| 缩容过度 | 缩容事件计数 | 1 小时内缩容 > 4 → WARN |
| 节点分配率 | 节点池 CPU 分配率 | > 70% 持续 15 分钟 → 扩容预警（Deployment §7.3） |

Grafana 面板：每服务一图（副本数、CPU/QPS/P99 目标 vs 实际、扩缩容事件时间线），接入 Prometheus-Grafana-Metrics 资源告警体系。

### 9.3 错误路径处理

| 错误路径 | 判定 | 处置 |
|----------|------|------|
| **HPA 触顶仍不够** | 副本 = max 且错误率上升 | 立即扩容节点池 + 审批临时上调 maxReplicas（Deployment §7.3） |
| **指标缺失** | 见 Section 3.4 | 保持副本数，告警，不缩容 |
| **CA 未触发** | PodPending 超 8 分钟 | CRITICAL，检查 CA 策略与节点配额 |
| **扩出副本持续不 Ready** | 就绪探针失败 > 3 周期 | 停止扩容评估，检查镜像/资源/OOM（Deployment §3.3 驱逐策略） |
| **误缩容（可用性受损）** | P99 > 500ms 且副本数下降 | 回滚缩容策略（加大 stabilizationWindow），复盘指标选择 |

---

## 10. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Operations Team |

---

*本文档是 SmartPose 云端后端 HPA 自动扩缩容的权威规范，副本边界与资源配额请以 [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) Section 4.1（配置总表）为唯一权威来源，容量规划与节点分配率参考 Section 7（容量规划），Pod 调度约束参考 Section 8（Pod 调度），微服务边界与网关限流参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.1（网关限流）与 Section 5（部署与扩展策略），线程池可观测性参考 [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) Section 6（可观测性），压测验证参考 [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) Section 4（测试场景设计），延迟目标参考 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1（各API延迟目标）。*
