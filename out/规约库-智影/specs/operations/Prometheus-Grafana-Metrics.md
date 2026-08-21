# SmartPose - 运维与部署：Prometheus 与 Grafana 监控指标

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) — Section 6 (基础设施组件资源), Section 7 (容量规划), Section 2.3 (环境差异矩阵)
- [HPA-AutoScaling-Policy](./HPA-AutoScaling-Policy.md) — Section 2 (HPA 配置), Section 4 (扩缩容规则)
- [Memory-And-GC-Tuning](./Memory-And-GC-Tuning.md) — Section 3.1 (JVM堆内存配置), Section 4.2 (GC调优策略)
- [Container-Image-Build-Standards](./Container-Image-Build-Standards.md) — Section 3 (镜像构建规范)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 4.2 (指标采集与告警阈值), Section 2.1 (网关限流)
- [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) — Section 3.5 (可观测性选型)
- [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) — Section 6 (线程池指标与告警阈值)
- [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) — Section 3.1 (各API延迟目标)
- [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) — Section 4 (测试场景设计)
- [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) — Section 3.1 (多AZ部署)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端的监控指标体系、采集链路、告警规则、Grafana 面板与 SLO 治理规范，确保：
- 全部 8 个微服务与数据中间件（PG16 / Redis7.2 / Kafka3.6 / ES8.10 / MinIO / ClickHouse）具备统一的指标采集基线
- 告警可解释、可分级、可追溯，杜绝告警风暴与漏报
- 监控数据支撑容量规划、压测分析与 HPA 扩缩容决策
- 可用性目标（≥ 99.9%）与云 API P99（< 500ms）通过 SLO 看板持续度量

### 1.2 指标方法论

| 方法论 | 适用场景 | 核心维度 | SmartPose 落地 |
|--------|----------|----------|----------------|
| **RED** | 面向服务（请求视角） | Rate（速率）、Errors（错误）、Duration（耗时） | 全量 HTTP 服务：`http_server_requests_seconds_*` |
| **USE** | 面向资源（系统视角） | Utilization（利用率）、Saturation（饱和）、Errors（错误） | CPU / 内存 / 磁盘 / 线程池 / 连接池 |
| **四大黄金指标** | 面向整体健康度 | 延迟、流量、错误、饱和度 | 服务总览看板统一呈现 |

**口径约定**：延迟一律以 **P50 / P95 / P99** 分级度量；流量以 **QPS** 度量（网关全局限流 10000 req/min，见 Cloud-Backend-Microservices Section 2.1）；错误率 = `5xx 请求数 / 总请求数`；饱和度以资源利用率与队列深度表达。

### 1.3 可观测性架构

```
┌──────────────────────────────────────────────────────────────────────────────┐
│                         应用层（8 个微服务）                                   │
│     Micrometer 1.12+  →  /actuator/prometheus (Prometheus 文本格式)           │
│     HTTP / JVM / 线程池 / HikariCP / Lettuce / Kafka 客户端 / 自定义业务指标    │
└──────────────────────────────────────────────────────────────────────────────┘
                                    │ scrape (15s)
                                    ▼
                    ┌────────────────────────────────┐
                    │   Prometheus (StatefulSet)      │
                    │   500m/1000m, 2Gi/4Gi, 保留30天 │
                    │   告警规则 + 记录规则             │
                    └────────────────────────────────┘
                       │                    │
         query / datasource            push alerts
                       ▼                    ▼
               ┌──────────────────┐   ┌──────────────────────┐
               │  Grafana 10+     │   │  Alertmanager         │
               │  面板 + 看板      │   │  HA 2 副本            │
               └──────────────────┘   └──────────────────────┘
                                            │ 路由 / 抑制 / 静默
                                            ▼
                              邮件 / Slack / 企业微信（按 severity）
```

---

## 2. 指标命名规范

### 2.1 Micrometer → Prometheus 命名转换

Micrometer 指标名采用**驼峰命名 + 点号分隔**，暴露到 Prometheus 时按以下规则转换：

| 转换规则 | 示例（Micrometer） | 示例（Prometheus） |
|----------|--------------------|--------------------|
| 驼峰拆分为下划线 | `http.server.requests` | `http_server_requests_seconds_*` |
| 单位后缀统一（Timer 加 `seconds`） | `jvm.gc.pause` | `jvm_gc_pause_seconds_*` |
| 字节类指标加 `bytes` | `jvm.memory.used` | `jvm_memory_used_bytes` |
| 计数型 Counter 加 `_total` | `hikaricp.connections.timeout` | `hikaricp_connections_timeout_total` |
| 自定义标签透传 | `executor.queued.tasks(type=io)` | `executor_queued_tasks{type="io"}` |

**命名约定**：时间单位为 `seconds`，字节单位为 `bytes`，比率单位为 `percent`；指标名必须小写、以下划线连接，禁止点号、中文与驼峰（自动转换除外）。

### 2.2 自定义指标命名

自定义业务指标统一使用 **`smartpose_`** 前缀，格式为 `smartpose_{域}_{事件}_total` / `smartpose_{域}_{状态}`：

| 指标名 | 类型 | 说明 |
|--------|------|------|
| `smartpose_orders_created_total` | Counter | 订单创建量（含 `market_status` 标签） |
| `smartpose_user_registrations_total` | Counter | 用户注册量（含 `user_type` 标签） |
| `smartpose_poses_published_total` | Counter | 姿势发布量 |
| `smartpose_training_sessions_total` | Counter | 训练会话数（Analytics 事件消费计数） |
| `smartpose_pose_download_bytes_total` | Counter | 姿势离线包下载流量 |
| `smartpose_offline_pack_duration_seconds` | Timer | 离线包打包耗时 |

### 2.3 标签规范

| 类别 | 标签 | 基数控制 |
|------|------|----------|
| **推荐标签** | `service`, `namespace`, `method`, `uri`, `status`, `outcome`, `type`, `quantile` | 白名单，固定枚举 |
| **禁止标签** | `user_id`, `order_id`, `request_id`, `trace_id`, `device_id`, 客户端 IP | 一律**禁止**作为指标标签（高基数会引爆时序基数） |
| **环境标签** | `env`（dev/staging/prod） | Prometheus 按环境独立实例，标签冗余但便于多环境对比 |

---

## 3. 应用指标目录

### 3.1 HTTP 指标（全部服务，自动采集）

| 指标名 | 类型 | 标签 | 说明 |
|--------|------|------|------|
| `http_server_requests_seconds_count` | Counter | `method,uri,status,exception` | 请求数（QPS 与错误率基线） |
| `http_server_requests_seconds_sum` | Counter | 同上 | 请求总耗时 |
| `http_server_requests_seconds_bucket` | Histogram | `le`（0.05~10s 桶） | 延迟分布，驱动 P50/P95/P99 |
| `http_server_requests_seconds_max` | Gauge | `method,uri,status` | 滚动窗口最大耗时 |

### 3.2 JVM 指标（全部 JVM 服务，自动采集）

| 指标名 | 类型 | 标签 | 说明 |
|--------|------|------|------|
| `jvm_memory_used_bytes` / `jvm_memory_max_bytes` | Gauge | `area,id` | 堆/非堆内存使用与上限 |
| `jvm_gc_pause_seconds_*` | Timer | `action,cause` | GC 停顿耗时（GC 频率与 STW 时长） |
| `jvm_gc_memory_allocated_bytes_total` | Counter | — | 分配速率（对象分配压力） |
| `jvm_threads_live_threads` / `jvm_threads_states_threads` | Gauge | `state` | 存活线程数与线程状态 |
| `jvm_classes_loaded_classes` | Gauge | — | 类加载数 |
| `process_cpu_usage` / `system_cpu_usage` | Gauge | — | 进程与系统 CPU 使用率 |

### 3.3 线程池指标（ExecutorServiceMetrics，见 Thread-Pool-And-Async-Constraint Section 6）

| 指标名 | 类型 | 标签 | 说明 |
|--------|------|------|------|
| `executor_queued_tasks` | Gauge | `type`（io/cpu/async/webhook） | 队列深度，**告警核心** |
| `executor_active_threads` | Gauge | `type` | 活跃线程数 |
| `executor_pool_size` | Gauge | `type` | 当前线程池大小 |
| `executor_completed_tasks_total` | Counter | `type` | 完成任务数 |
| `executor_seconds_*` | Timer | `type` | 任务执行耗时 |

### 3.4 数据库连接池（HikariCP，自动采集）

| 指标名 | 类型 | 说明 |
|--------|------|------|
| `hikaricp_connections` | Gauge | 连接池总连接数 |
| `hikaricp_connections_active` / `hikaricp_connections_idle` | Gauge | 活跃 / 空闲连接 |
| `hikaricp_connections_pending` | Gauge | 等待获取连接的线程数（连接池饱和信号） |
| `hikaricp_connections_timeout_total` | Counter | 获取连接超时次数 |
| `hikaricp_connection_creation_seconds_*` | Timer | 连接创建耗时 |

### 3.5 Redis / Kafka 客户端指标

| 指标名 | 类型 | 标签 | 说明 |
|--------|------|------|------|
| `lettuce_command_*` | Timer/Counter | `command,host` | Redis 命令耗时与调用量（Lettuce） |
| `kafka_consumer_fetch_manager_records_lag` | Gauge | `topic,partition` | 消费落后（Kafka 3.6 消费者） |
| `kafka_producer_record_send_total` / `kafka_producer_record_error_total` | Counter | `topic` | 消息发送量与失败量 |
| `kafka_consumer_fetch_manager_records_consumed_total` | Counter | `topic` | 消费吞吐 |

### 3.6 自定义业务指标

| 指标名 | 类型 | 说明 | 消费方 |
|--------|------|------|--------|
| `smartpose_orders_created_total` | Counter | 订单量（Market Service） | 业务看板 / SLO |
| `smartpose_user_registrations_total` | Counter | 注册量（Auth Service） | 业务看板 |
| `smartpose_poses_published_total` | Counter | 姿势发布量（Pose Service） | 业务看板 |
| `smartpose_training_sessions_total` | Counter | 训练会话数（Analytics Service，消费 `training.completed` 事件） | 业务看板 |

> **端侧推理延迟（P95 < 50ms）不在后端采集**；后端仅通过 Sync Service 的 `training.completed` 事件与同步 QPS 间接关联，端侧指标由移动端遥测单独上报（见 Mobile-App-Layer-Architecture 可观测性章节）。

---

## 4. 采集与配置

### 4.1 Spring Boot 端点暴露（application.yml）

```yaml
management:
  endpoints:
    web:
      exposure:
        include: health,info,prometheus,metrics
  metrics:
    tags:
      application: ${spring.application.name}   # 统一打上 service 标签
    export:
      prometheus:
        enabled: true
    distribution:
      percentiles-histogram:
        http.server.requests: true              # 启用分桶直方图（P99 计算依赖）
      percentiles:
        http.server.requests: [0.50, 0.95, 0.99]
  prometheus:
    metrics:
      export:
        pushgateway:
          enabled: false
```

> **依赖**：`spring-boot-starter-actuator` + `micrometer-registry-prometheus`（Micrometer 1.12+，见 Cloud-Backend-Stack-Selection Section 3.5）。

### 4.2 Prometheus 抓取配置

Prometheus 以 StatefulSet 部署（500m/1000m, 2Gi/4Gi，数据保留 **30 天**，块存储，见 Deployment-And-Resource-Limits Section 6），通过 Kubernetes ServiceMonitor 自动发现服务：

```yaml
# ServiceMonitor（smartpose-observability 命名空间）
apiVersion: monitoring.coreos.com/v1
kind: ServiceMonitor
metadata:
  name: smartpose-apps
  namespace: smartpose-observability
spec:
  selector:
    matchLabels:
      app.kubernetes.io/part-of: smartpose
  namespaceSelector:
    matchNames: [smartpose-gateway, smartpose-core]
  endpoints:
    - port: http-metrics
      path: /actuator/prometheus
      interval: 15s            # 抓取间隔 15s
      scrapeTimeout: 10s
      relabelings:
        - sourceLabels: [__meta_kubernetes_pod_label_app_kubernetes_io_name]
          targetLabel: service
```

### 4.3 指标保留策略

| 数据层 | 保留周期 | 说明 |
|--------|----------|------|
| Prometheus 原始序列（15s 粒度） | **30 天** | 块存储，按块压缩 |
| Recording rule 降采样 | 90 天（长期看板） | 通过远端存储 / 聚合规则持久化 |
| Loki 日志 | 14 天 | 与指标关联排障 |
| Jaeger 链路 | 采样率 10%，存储 30Gi | 仅 10% 采样，压测期可调高至 50% |

### 4.4 时序基数治理

| 治理手段 | 配置示例 | 目的 |
|----------|----------|------|
| **标签白名单** | 见下方 relabel 示例 | 只保留固定枚举标签，丢弃高基数标签 |
| **抓取侧裁剪** | `metric_relabel_configs` 丢弃 `uri` 高基数路径 | 控制序列数量 |
| **`uri` 归一化** | 路径模板化（`/poses/{id}` → `/poses/{id}`） | 防止动态 ID 分裂时序 |
| **基数监控** | `sum(scrape_series_added)` 监控单次抓取新增序列 | 发现基数爆炸源 |

```yaml
# prometheus.yml 抓取侧裁剪示例
scrape_configs:
  - job_name: smartpose-apps
    kubernetes_sd_configs:
      - role: pod
    metric_relabel_configs:
      - sourceLabels: [__name__]
        regex: "http_server_requests_seconds_(bucket|count|sum)"
        action: keep
      - sourceLabels: [uri]
        regex: "/(auth|users|poses|market|sync|analytics|notifications)/.*"
        action: keep
```

---

## 5. 告警规则

> 告警规则由 Prometheus 统一评估，push 到 Alertmanager 路由分级。阈值与 Cloud-Backend-Microservices Section 4.2 的采集基线严格一致。

### 5.1 资源告警规则

| 规则名 | PromQL（示意） | `for` | severity | summary / description |
|--------|----------------|-------|----------|-----------------------|
| **HighCPUUsage** | `sum by (pod) (rate(container_cpu_usage_seconds_total{namespace=~"smartpose-.*"}[5m])) / sum by (pod) (kube_pod_container_resource_limits{resource="cpu"}) * 100 > 80` | 10m | critical | Pod CPU 超过 80% |
| **HighMemoryUsage** | `sum by (pod) (container_memory_working_set_bytes{namespace=~"smartpose-.*"}) / sum by (pod) (kube_pod_container_resource_limits{resource="memory"}) * 100 > 85` | 10m | critical | Pod 内存超过 85%（OOM 风险） |
| **HighDiskUsage** | `sum by (node) ((1 - node_filesystem_avail_bytes / node_filesystem_size_bytes) * 100) > 85` | 15m | critical | 节点磁盘超过 85% |
| **PodRestarting** | `increase(kube_pod_container_status_restarts_total[1h]) > 5` | 0m | critical | 1 小时内重启超过 5 次 |
| **PodCrashLoopBackOff** | `kube_pod_container_status_waiting_reason{reason="CrashLoopBackOff"} == 1` | 5m | critical | 持续 CrashLoopBackOff |
| **NodeNotReady** | `kube_node_status_condition{condition="Ready",status="false"} == 1` | 5m | critical | 节点 NotReady，触发 PDB 迁移 |
| **PrometheusTargetDown** | `up == 0` | 2m | critical | 抓取目标离线（服务宕机） |
| **ThreadPoolQueueHigh** | `executor_queued_tasks{type="io"} > 150` | 5m | warning | IO 队列 > 75%（150/200） |
| **ThreadPoolQueueCritical** | `executor_queued_tasks{type="io"} > 190` | 2m | critical | IO 队列 > 95%（190/200） |
| **AsyncTaskRejected** | `increase(executor_rejected_total[1m]) > 10` | 1m | warning | 异步任务拒绝 > 10 次/分钟 |

**阈值总表**（与 Deployment-And-Resource-Limits Section 7 的容量分配率联动）：

| 资源 | WARN | CRITICAL | 依据 |
|------|------|----------|------|
| CPU 使用率 | > 70% (15m) | > 80% (10m) | Cloud-Backend-Microservices §4.2 / 容量 70% 目标 |
| 内存使用率 | > 80% (15m) | > 85% (10m) | Cloud-Backend-Microservices §4.2 |
| IO 线程池队列 | > 150 (75%) | > 190 (95%) | Thread-Pool-And-Async-Constraint §6.2 |
| 异步拒绝 | > 10 次/分 | > 50 次/分 | Thread-Pool-And-Async-Constraint §6.2 |
| 活跃/最大线程比 | > 80% | — | Thread-Pool-And-Async-Constraint §6.2 |

**规则 YAML 示例（HighCPUUsage / PodRestarting）**：

```yaml
groups:
  - name: smartpose-resource.rules
    rules:
      - alert: HighCPUUsage
        expr: |
          sum by (namespace, pod) (rate(container_cpu_usage_seconds_total{namespace=~"smartpose-.*"}[5m]))
            / sum by (namespace, pod) (kube_pod_container_resource_limits{resource="cpu"}) * 100 > 80
        for: 10m
        labels:
          severity: critical
        annotations:
          summary: "Pod CPU 使用率超过 80%（{{ $labels.pod }}）"
          description: "{{ $labels.pod }} 当前 CPU 使用率 {{ $value }}%，持续 10 分钟，请结合 HPA 与容量分配率评估扩容。"
      - alert: PodRestarting
        expr: increase(kube_pod_container_status_restarts_total[1h]) > 5
        for: 0m
        labels:
          severity: critical
        annotations:
          summary: "Pod 频繁重启（{{ $labels.pod }}）"
          description: "{{ $labels.pod }} 1 小时内重启 {{ $value }} 次，可能存在 OOMKill 或 CrashLoopBackOff，请检查探针与资源限制。"
```

### 5.2 应用告警

| 规则名 | PromQL（示意） | 阈值 | severity |
|--------|----------------|------|----------|
| **HighErrorRate** | `sum by (service) (rate(http_server_requests_seconds_count{status=~"5.."}[5m])) / sum by (service) (rate(http_server_requests_seconds_count[5m])) * 100` | > 5%，持续 5m | critical |
| **HighP99Latency** | `histogram_quantile(0.99, sum by (le) (rate(http_server_requests_seconds_bucket[5m])))` | > 1s，持续 10m | critical |
| **SlowP95Latency** | 同上（0.95） | > 500ms，持续 15m | warning |
| **QueueBacklog** | `executor_queued_tasks{type="io"}` | > 150 / > 190 | warning / critical |
| **DBConnectionPoolSaturation** | `hikaricp_connections_pending` | > 20，持续 5m | warning |
| **KafkaConsumerLag** | `kafka_consumer_fetch_manager_records_lag{service="analytics-service"}` | > 10000，持续 10m | warning |

```yaml
      - alert: HighP99Latency
        expr: |
          histogram_quantile(0.99,
            sum by (service, le) (rate(http_server_requests_seconds_bucket[5m]))) > 1
        for: 10m
        labels:
          severity: critical
        annotations:
          summary: "P99 延迟超过 1s（{{ $labels.service }}）"
          description: "{{ $labels.service }} P99 延迟 {{ $value }}s 持续 10 分钟，超出 Cloud-API-P99-Latency-SLA §3.1 目标（P99 < 500ms）2 倍，请排查慢查询与下游依赖。"
```

### 5.3 业务告警

| 规则名 | PromQL（示意） | 阈值 | severity |
|--------|----------------|------|----------|
| **OrdersDrop** | `sum(rate(smartpose_orders_created_total[5m])) / (sum(rate(smartpose_orders_created_total[5m])) offset 1h)` | 异常下降 > 50% | critical |
| **RegistrationsDrop** | `sum(rate(smartpose_user_registrations_total[5m])) / (sum(rate(smartpose_user_registrations_total[5m])) offset 1h)` | 异常下降 > 50% | warning |
| **TrainingSessionsDrop** | `sum(rate(smartpose_training_sessions_total[5m])) / (sum(rate(smartpose_training_sessions_total[5m])) offset 1d)` | 异常下降 > 50% | warning |

```yaml
      - alert: OrdersDrop
        expr: |
          (sum(rate(smartpose_orders_created_total[5m]))
            / clamp_min(sum(rate(smartpose_orders_created_total[5m])) offset 1h, 0.01) - 1) * 100 < -50
        for: 10m
        labels:
          severity: critical
        annotations:
          summary: "订单量异常骤降（{{ $labels.service }}）"
          description: "订单量较 1 小时前下降超过 50%，请排查支付网关、市场服务与上游事件链路（order.completed）。"
```

---

## 6. Grafana 面板设计

Grafana 10+ 单副本部署（250m/500m, 256Mi/512Mi，持久化 10Gi，见 Deployment-And-Resource-Limits Section 6），统一对接 Prometheus 数据源。

### 6.1 面板清单

| 面板 | 层级 | 数据源 | 关键变量 | 说明 |
|------|------|--------|----------|------|
| **服务总览** | 全局 | Prometheus | `service`, `env` | 黄金指标总览（QPS/延迟/错误/饱和度） |
| **SLO 看板** | 全局 | Prometheus + 记录规则 | `slo` | 可用性、P99 目标、错误预算燃烧 |
| **JVM 详情** | 单服务 | Prometheus | `service`, `pod` | 堆内存、GC、线程、类加载 |
| **中间件总览** | 基础设施 | Prometheus | `namespace` | PG / Redis / Kafka / ES / MinIO / ClickHouse |
| **业务看板** | 全局 | Prometheus | — | 订单、注册、姿势发布、训练会话 |
| **容量看板** | 全局 | Prometheus | `node` | 节点分配率、节点池水位（联动扩容） |

### 6.2 关键面板 PromQL 示例

```promql
# QPS（服务总览）
sum by (service) (rate(http_server_requests_seconds_count[1m]))

# P99 延迟（服务总览）
histogram_quantile(0.99, sum by (le) (rate(http_server_requests_seconds_bucket[5m])))

# 错误率 %（服务总览）
sum by (service) (rate(http_server_requests_seconds_count{status=~"5.."}[5m]))
  / sum by (service) (rate(http_server_requests_seconds_count[5m])) * 100

# JVM 堆内存（JVM 详情）
sum by (id) (jvm_memory_used_bytes{area="heap"})

# GC 停顿（JVM 详情）
sum by (quantile) (jvm_gc_pause_seconds_quantile)

# IO 线程池队列水位（服务总览 · 饱和度）
executor_queued_tasks{type="io"} / 200 * 100

# 数据库连接池活跃连接（中间件总览）
sum by (service) (hikaricp_connections_active)

# Kafka 消费落后（中间件总览）
max by (topic) (kafka_consumer_fetch_manager_records_lag)

# 订单量趋势（业务看板）
sum(rate(smartpose_orders_created_total[5m]))
```

---

## 7. Alertmanager 路由

Alertmanager 高可用 **2 副本** 部署（100m/200m, 128Mi/256Mi，见 Deployment-And-Resource-Limits Section 6），配置数据持久化在 ConfigMap，采用 gossip 协议同步去重。

### 7.1 路由树

```yaml
route:
  group_by: ['alertname', 'service', 'namespace']
  group_wait: 30s          # 同类告警聚合等待
  group_interval: 5m
  repeat_interval: 4h      # critical 每 4 小时重发，其余 24h
  receiver: 'default'
  routes:
    - matchers: ['severity=critical']
      receiver: 'pager-critical'           # 企业微信 + 邮件（值班）
      repeat_interval: 4h
    - matchers: ['severity=warning']
      receiver: 'slack-warning'            # Slack #smartpose-alerts
      repeat_interval: 24h
    - matchers: ['severity=info']
      receiver: 'slack-info'               # Slack #smartpose-info
      continue: false
    - matchers: ['job=~"node|kube-state"']
      receiver: 'slack-infra'              # 基础设施告警单独分流

receivers:
  - name: 'pager-critical'
    email_configs:
      - to: 'oncall@smartpose.io'
        send_resolved: true
    webhook_configs:
      - url: 'http://wecom-bot/smartpose-critical'   # 企业微信告警群
  - name: 'slack-warning'
    slack_configs:
      - api_url: 'https://hooks.slack.com/services/...'
        channel: '#smartpose-alerts'
  - name: 'slack-info'
    slack_configs:
      - api_url: 'https://hooks.slack.com/services/...'
        channel: '#smartpose-info'
```

### 7.2 静默与抑制

| 机制 | 用途 | 示例 |
|------|------|------|
| **静默（Silence）** | 计划内维护、已知事件 | 压测窗口内静默 `OrdersDrop`；发布窗口静默 `PodRestarting` |
| **抑制（Inhibit）** | 根因抑制表象 | 节点 NotReady 抑制其全部 Pod 告警；服务宕机抑制其 P99 与错误率告警 |

```yaml
inhibit_rules:
  - source_matchers: ['severity=critical', 'alertname=NodeNotReady']
    target_matchers: ['alertname=~"HighCPUUsage|HighP99Latency|HighErrorRate"']
    equal: ['node']
  - source_matchers: ['alertname=PrometheusTargetDown']
    target_matchers: ['alertname=~"HighP99Latency|HighErrorRate|QueueBacklog"']
    equal: ['instance']
```

---

## 8. SLO 与错误预算

### 8.1 SLO 定义

| SLO | 目标 | 窗口 | 度量来源 |
|-----|------|------|----------|
| **可用性** | ≥ 99.9%（错误率 ≤ 0.1%） | 滚动 30 天 | `http_server_requests_seconds_count{status=~"5.."}` |
| **云 API P99 延迟** | P99 < 500ms | 滚动 30 天 | `histogram_quantile(0.99, ...)`（Cloud-API-P99-Latency-SLA §3.1） |
| **SLO 目标依据** | — | — | Cloud-API-P99-Latency-SLA §3.1（P99 < 500ms）、可用性 99.9% |

### 8.2 错误预算计算

```
错误预算 = (1 - SLO) × 窗口
可用性 99.9% × 30 天 → 错误预算 = 0.1% × 30d = 0.03 天 ≈ 43.2 分钟
P99 延迟 SLO → 每 5 分钟采样桶内 P99 < 500ms 的比例 ≥ 99.9%
```

**燃烧率（burn rate）**：`燃烧率 = 实际错误率 / 允许错误率`。燃烧率 = 1 表示按 SLO 预算速度匀速消耗；> 1 表示超速消耗，需按燃烧率触发分级告警。

### 8.3 燃烧率告警（多窗口多重告警）

| 燃烧率 | 窗口 | 累计消耗错误预算 | severity | 说明 |
|--------|------|------------------|----------|------|
| ≥ 14.4 | 5m（同时 1h 窗口复核） | ≥ 2%（1h 内） | critical | 立即响应，页面告警 |
| ≥ 6 | 1h（同时 6h 窗口复核） | ≥ 25%（6h 内） | critical | 严重超预算 |
| ≥ 3 | 1h / 6h 窗口 | — | warning | 关注但不立即处理 |
| ≥ 1 | 3d 窗口 | — | info | 长期慢速消耗提醒 |

```promql
# 燃烧率（关键示例：14.4×，1h 窗口）
sum(rate(http_server_requests_seconds_count{status=~"5.."}[1h]))
  / (sum(rate(http_server_requests_seconds_count[1h])) * 0.001) > 14.4
```

**错误预算治理**：

| 消耗状态 | 动作 |
|----------|------|
| 燃烧率连续 1h > 6 | 触发发布冻结，回滚最近变更，值班介入 |
| 月度预算消耗 ≥ 80% | 启动 SLO 复盘，评估容量与限流策略 |
| 预算耗尽（100%） | 按严重事故处理，跨团队复盘并输出改进项 |

---

## 9. 压测联动

压测执行规范详见 [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) Section 4（测试场景设计）。监控指标在压测期承担**基线记录与瓶颈定位**职能。

### 9.1 压测期监控清单

| 监控项 | 指标 | 判定 |
|--------|------|------|
| 吞吐基线 | `sum(rate(http_server_requests_seconds_count[1m]))` | 对比 Cloud-Backend-Microservices §2.1 网关目标 ~800 req/s/副本 |
| 延迟退化 | P50/P95/P99 直方图 | P99 峰值需 < 500ms（目标值 2 倍即触发告警） |
| 错误率 | 5xx 占比 | 压测期 > 5% 视为容量瓶颈 |
| 资源水位 | CPU / 内存 / 线程池队列 | CPU > 80%、队列 > 95% 即为扩展拐点 |
| 依赖瓶颈 | HikariCP pending / Kafka lag / ES 队列 | 识别中间件侧压力 |

### 9.2 容量基线与扩缩容联动

```
容量基线（由压测标定）：
  日常峰值 QPS（全网关）  : 8,000 req/s
  单副本处理能力          : ~2,000 req/s（P95 < 100ms）
  峰值（双11 × 3）       : 24,000 req/s → 需要 ~12 副本，HPA Max 限制 8 → 触发网关限流保护
  目标 CPU 分配率        : ≤ 70%（扩容预警 70%，紧急扩容 80%）
  目标内存分配率          : ≤ 80%
```

| 阶段 | 触发条件（监控驱动） | 动作 |
|------|----------------------|------|
| 日常监控 | 峰值分配率 > 60% | 观察，准备扩容 |
| 扩容预警 | 峰值分配率 > 70% 持续 15m | 评估节点池扩容，24h 内完成 |
| 紧急扩容 | HPA 达 Max 且错误率上升 | 立即扩容节点池，临时提升 Max 副本 |
| 回缩治理 | 分配率 < 40% 持续 7 天 | 降配节点池，回收资源 |

压测产出的容量基线回填 Prometheus **记录规则**（如 `smartpose:service_capacity_max`），供 Grafana 容量看板与 HPA 决策实时对照。

---

## 10. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Operations Team |

---

*本文档是 SmartPose 监控指标体系与告警治理的权威定义，部署资源请参考 [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) Section 6（基础设施组件资源），自动扩缩容请参考 [HPA-AutoScaling-Policy](./HPA-AutoScaling-Policy.md) Section 4（扩缩容规则），JVM 调优请参考 [Memory-And-GC-Tuning](./Memory-And-GC-Tuning.md) Section 3.1（JVM堆内存配置），指标采集基线请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 4.2（指标采集与告警阈值），技术栈选型请参考 [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) Section 3.5（可观测性选型），线程池告警阈值请参考 [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) Section 6.2（告警阈值），延迟目标请参考 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1（各API延迟目标），压测联动请参考 [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) Section 4（测试场景设计），容灾设计请参考 [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) Section 3.1（多AZ部署）。*
