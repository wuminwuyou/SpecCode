# SmartPose - 运维与部署：超时、重试与熔断策略

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 2.2 (幂等键), Section 2.4 (错误码体系), Section 3.3 (刷新令牌), Section 5.1 (离线包下载), Section 6 (WebSocket心跳)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2.1 (API Gateway), Section 3.1 (服务间同步超时), Section 3.2 (异步事件)
- [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) — Section 2.2 (线程池配置标准), Section 3.1 (线程池拒绝策略)
- [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) — Section 4.1 (各微服务资源配置), Section 7 (容量规划)
- [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) — Section 3.1 (各API延迟目标)
- [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) — Section 3.1 (多AZ部署), Section 4.2 (故障恢复时间目标)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端与移动端在完整请求链路中的 **超时（Timeout）、重试（Retry）与熔断（Circuit Breaker）** 标准，确保：
- 故障请求**快速失败**，避免线程、连接与数据库连接池被慢请求耗尽
- 对可恢复的临时故障进行**有限次退避重试**，提升请求成功率
- 对持续故障的依赖实施**熔断保护**，防止故障级联与雪崩
- 在部分依赖故障时仍满足 **云 API P99 < 500ms** 与 **可用性 ≥ 99.9%** 的目标（见 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1）

### 1.2 三机制的关系

超时、重试与熔断构成层层递进的故障处理链路，舱壁在横向提供资源隔离：

```
用户请求 ──超时失败──▶ ② 重试(指数退避+抖动) ──连续失败──▶ ③ 熔断器(OPEN→快速失败/降级)
        │ ① 超时控制                                        │
        └──────────── ④ 舱壁隔离：各依赖资源池相互隔离，故障不扩散 ◀─┘
```

### 1.3 核心原则

| 原则 | 说明 |
|------|------|
| **快速失败 (Fail Fast)** | 超时/熔断打开后立即返回错误或降级响应，不占用下游资源 |
| **有限重试 (Limited Retry)** | 仅对可恢复错误重试，次数有上限，防止无限制重试 |
| **熔断保护 (Circuit Breaking)** | 依赖连续失败即熔断，恢复需经过半开探测，避免雪崩 |
| **避免重试风暴 (No Retry Storm)** | 退避 + 抖动 + 全局重试配额，防止多端并发重试放大故障 |
| **超时链路自洽** | 调用方超时 < 被调用方超时 < 网关读超时，超时在源头生效 |

> **超时链路自洽原则**：若调用方超时 ≥ 被调用方超时，超时可能先由上游触发，调用方拿到的将是上游失败响应而非自己的超时控制，重试语义错乱。

---

## 2. 超时配置

### 2.1 网关超时配置

网关（Spring Cloud Gateway）是第一道入口超时控制点，基础配置见 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.1：**连接超时 3s，读取超时 10s（大文件上传除外）**。

**分层超时配置表**：

| 层 | 连接超时 (connect) | 读取超时 (read) | 写入超时 (write) | 说明 |
|------|--------------------|-----------------|------------------|------|
| **Ingress-NGINX** | 5s | 60s | 60s | 公网入口，为网关转发与 CDN 回源保留余量 |
| **API Gateway** | 3s | 10s | 30s | 权威基线；大文件走流式转发不适用读超时 |
| **HTTP Client (服务间)** | 300ms | 见 Section 2.2 | 5s | 遵循超时矩阵 |
| **CDN 下载** | 3s | 见 Section 3.1 | — | 离线包走独立下载超时 |

**网关超时配置示例**：

```yaml
spring.cloud.gateway.httpclient:      # application.yml — Spring Cloud Gateway
  connect-timeout: 3000               # 连接超时 3s
  response-timeout: 10s               # 读取超时 10s
  pool.max-connections: 2000
smartpose.gateway.route-overrides:    # 大文件下载路由放宽读超时（流式转发）
  - path: /api/v1/poses/{id}/offline-pack
    response-timeout: 5m
```

### 2.2 服务间调用超时矩阵

服务间同步调用（REST）超时基线来自 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 3.1，完整矩阵如下：

| 调用场景 | 调用方 | 被调用方 | 连接超时 | 读取超时 | 总预算 |
|----------|--------|----------|----------|----------|--------|
| 用户认证验证 | API Gateway | Auth Service | 300ms | 2s | **2s** |
| 订单支付后解锁姿势 | Market Service | Pose Service | 500ms | 5s | **5s** |
| 同步时获取用户信息 | Sync Service | User Service | 300ms | 3s | **3s** |
| 姿势详情回填创作者信息 | Pose Service | User Service | 300ms | 2s | 2s |
| 订单状态变更通知 | Market Service | Notification Service | 300ms | 3s | 3s |
| 购买后推送姿势包 | Market Service | Sync Service | 300ms | 3s | 3s |

> **超时边界约束**：单次调用总预算 ≤ 5s；同步链路串行调用 ≤ 2 跳，避免端到端延迟超出网关 10s 读超时；超过 2 跳改为 [Kafka 异步事件](../02-ARCH/Cloud-Backend-Microservices.md) Section 3.2 解耦。

**超时实现约束**：

| 约束项 | 规则 |
|--------|------|
| 连接超时 | 必须 < 读取超时（连接建立占比 ≤ 20%） |
| 读取超时 | 必须 < 被调用方自身超时（见 1.3 链路自洽原则） |
| 线程阻塞 | 禁止无限阻塞（`Future.get()` 必须带超时参数） |
| 异常映射 | 超时统一抛 `TimeoutException` → 网关映射为错误码 `1002 upstream_timeout` (504) |

### 2.3 数据库、缓存与外部支付网关超时

| 依赖 | 连接超时 | 读取/执行超时 | 说明 |
|------|----------|---------------|------|
| **PostgreSQL** | 2s | 3s | 慢查询见 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 4.2 |
| **Redis** | 300ms | 500ms | 缓存访问要求低延迟；失败快速降级直查 DB |
| **Elasticsearch** | 2s | 3s | 姿势全文搜索 |
| **Kafka** | — | 30s (发送确认) | 异步事件不阻塞主链路，失败走重试主题 |
| **MinIO / S3** | 3s | 30s | 对象存储（离线包打包/资产上传） |
| **Stripe / PayPal** | 3s | 8s | 外部支付网关；超时后**不得自动重试扣款**，走定时对账（错误码 6001 payment_failed） |

**连接池超时**（与 Deployment-And-Resource-Limits Section 4.1 资源上限联动）：

| 池 | 最大连接 | 等待超时 | 饱和行为 |
|----|----------|----------|----------|
| PostgreSQL 连接池 (HikariCP) | 20/服务 | 3s | `connectionTimeout=3000`，超时抛 `SQLTransientConnectionException` |
| Redis 连接池 (Lettuce) | 50/服务 | 1s | 超时返回缓存未命中，降级直查 DB |
| 外部 HTTP 连接池 | 100/服务 | 5s | 超时抛 `ConnectTimeoutException`，进入重试判定 |

---

## 3. 下载超时配置

### 3.1 下载超时配置

本节定义大文件（离线包）下载的超时标准。离线包下载端点 `GET /api/v1/poses/{id}/offline-pack` 返回 CDN 预签名 URL，**URL 有效期 3600s**（见 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 5.1）。

**两段式超时模型**：① 申请 URL（控制面，走网关）`GET /api/v1/poses/{id}/offline-pack`，网关读取超时 10s（小响应），URL 有效期 3600s、过期重新申请；② CDN 下载（数据面，直连 CDN），建立连接超时 5s、单次读取超时 30s（连续 30s 无数据即中断）、完整包最大 15min，超时标记失败并支持续传。

**按网络环境超时标准**：

| 网络条件 | 建立连接 | 首字节 (TTFB) | 完整包总时长上限 | 行为 |
|----------|----------|---------------|------------------|------|
| Wi-Fi | 5s | 3s | 10 min | 正常下载 |
| 4G/5G | 5s | 5s | 15 min | 正常下载，允许续传 |
| 弱网/切网 | 5s | 10s | 无硬上限 | 必须断点续传，禁止整包重下 |

> **下载失败处理**：下载中途失败（超时/断网/URL 过期）允许重试，遵循 Section 4 退避策略；每次重试前校验 URL 剩余有效期，不足 60s 则重新申请（获得新 3600s 有效期）。

### 3.2 分片与断点续传

| 配置项 | 值 | 说明 |
|--------|-----|------|
| 分片大小 | 2 MiB | CDN 支持 HTTP Range 请求 |
| 并发分片数 | 2（弱网 1） | 避免弱网下并发放大丢包 |
| 进度记录 | 每分片完成后落盘 | 本地持久化，App 重启不丢失 |
| 续传校验 | 每分片按 manifest `checksum` 校验 | 见 Edge-Cloud-Protocol-Specs Section 5.1 |
| 整体校验 | 下载完成后校验整包 `checksum` | 不一致仅重下失败分片 |

**分片请求示例**：`Range: bytes=2097152-4194303` → `HTTP 206 Partial Content`，头 `Content-Range: bytes 2097152-4194303/14800000`；已缓存分片返回 `304 Not Modified`。

---

## 4. 重试策略

### 4.1 重试策略

重试仅适用于**可恢复的临时故障**，判定依据结合错误码体系（[Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 2.4）与异常类型：

| 错误类型 | 代表错误码 / 异常 | HTTP 状态 | 是否重试 | 原因 |
|----------|--------------------|-----------|----------|------|
| 网络连接错误 | `ConnectTimeoutException` / 连接重置 | — | ✅ 重试 | 网络瞬时抖动，可恢复 |
| 服务不可用 | `1001 service_unavailable` | 503 | ✅ 有限次 | 瞬时过载，退避后可能恢复 |
| 上游超时 | `1002 upstream_timeout` | 504 | ✅ 有限次 | 高负载下重试可能成功 |
| 读取超时 | `ReadTimeoutException` | — | ✅ 有限次 | 需配合幂等键防止重复写 |
| 客户端参数错误 | `3xxx` / `3001 validation_error` | 400 | ❌ 不重试 | 重试必然失败 |
| 资源不存在 | `4001 resource_not_found` | 404 | ❌ 不重试 | 业务状态错误 |
| 资源/版本冲突 | `4004 version_conflict` / `4002 resource_conflict` | 409 | ❌ 不重试 | 破坏幂等性，需重新拉取数据 |
| 同步冲突 | `7001 sync_conflict` | 409 | ❌ 不重试 | 需走冲突解决流程 |
| 支付失败 | `6001 payment_failed` | 400 | ❌ 不重试 | 涉及资金，需用户介入或对账 |
| 认证过期 | `2002 token_expired` | 401 | 重试前刷新 | 刷新 Token 后重试一次 |

**重试判定决策流程**：请求异常 → 校验幂等键 → 判定可重试（不可重试直接返回失败）→ 超过 `maxAttempts` 则返回最终失败（透传上游错误码）→ 否则计算 `退避 = 基数×multiplier^(n-1) + 抖动` 等待后重试。

### 4.2 重试参数与退避算法

采用 **指数退避 + 全抖动（Full Jitter）**：`延迟 = random(0, base × multiplier^(attempt-1))`，可显著降低重试请求的同步聚集效应。

**完整重试参数表**：

| 调用场景 | 最大重试次数 | 退避基数 | 乘数 | 抖动因子 | 最大退避 | 总耗时预算 |
|----------|-------------|----------|------|----------|----------|------------|
| 网关 → Auth 认证 | 2 | 200ms | 2.0 | 0.5 | 800ms | ~1s（≤ 2s 超时） |
| Market → Pose 解锁 | 2 | 500ms | 2.0 | 0.5 | 2s | ~3.5s（≤ 5s 超时） |
| Sync → User 用户信息 | 2 | 300ms | 2.0 | 0.5 | 1.2s | ~2.1s（≤ 3s 超时） |
| CDN 下载 (分片) | 3 | 1s | 2.0 | 0.5 | 4s | 支持断点续传 |
| 移动端 API 调用 | 2 | 1s | 2.0 | 0.5 | 4s | ~7s |
| 移动端离线队列 | 5 | 5s | 2.0 | 0.5 | 80s | 后台任务，无严格预算 |

> **约束**：重试总耗时（次数 × 退避）必须 ≤ 该调用允许的总超时预算；否则先放弃重试并快速失败，保证 P99 目标。

**Resilience4j Retry 配置示例**（服务间调用）：

```yaml
resilience4j.retry:
  instances:
    auth-call:
      maxAttempts: 3                      # 首次 + 2 次重试
      waitDuration: 200ms
      enableExponentialBackoff: true
      exponentialBackoffMultiplier: 2.0
      enableRandomizedWait: true
      randomizedWaitFactor: 0.5           # 抖动因子 0.5
      retryExceptions: [ java.net.ConnectException, java.net.SocketTimeoutException,
                         com.smartpose.common.exception.UpstreamTimeoutException ]  # 1002
      ignoreExceptions: [ com.smartpose.common.exception.ValidationException,
                          com.smartpose.common.exception.PaymentFailedException ]   # 6001
```

```java
@Retry(name = "auth-call", fallbackMethod = "authFallback")
@CircuitBreaker(name = "auth-cb", fallbackMethod = "authFallback")
public AuthVerifyResult verifyToken(String token) { /* 调用 Auth Service */ }
```

### 4.3 幂等保护

- 所有**写操作**（创建姿势、购买、上传同步记录等）由客户端生成 `X-Idempotency-Key` 请求头（UUID），见 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 2.2。
- 服务端按（用户, 幂等键）缓存处理结果：重复请求返回首次结果，不重复执行业务。
- **必须重试的写操作**（如 503/504 后重试）在重试时必须携带**同一个**幂等键，否则可能重复写入。

```http
POST /api/v1/market/poses/pose_123/purchase HTTP/1.1
X-Idempotency-Key: 9f1c2b3d-4e5a-4f67-8a9b-c0d1e2f3a4b5
```

**幂等表（TTL）**：已处理结果缓存 24h；支付类幂等依赖支付网关 `idempotency_key`，重复扣款通过定时对账任务发现并退款。

### 4.4 重试风暴防护

| 防护手段 | 实现 | 目标 |
|----------|------|------|
| **全抖动延迟** | 每设备/每请求随机化退避延迟 | 打散重试到达时间，避免同步尖峰 |
| **全局重试配额** | 网关侧按用户限制重试 ≤ 10 次/min，超限返回 429 | 防止单用户重试放大 |
| **重试预算** | 熔断半开期间动态下调重试次数（可降为 0） | 故障期主动收敛重试 |
| **禁止级联重试** | 重试仅发生在客户端/网关一层，服务端不重试其下游 | 阻断重试风暴多跳放大 |
| **随机首跳延迟** | 离线队列启动后加 0~30s 随机延迟 | 避免 App 大批量回连同步重试 |

**离线队列重试状态机**：`PENDING ──▶ IN_PROGRESS ──成功──▶ DONE`；失败按指数退避回 `RETRY_QUEUE`，最大 5 次，超限进入 `FAILED` 次日窗口重放。

---

## 5. 熔断机制

### 5.1 Resilience4j 配置

熔断框架采用 **Resilience4j**（Spring Cloud 生态），以依赖为单位注册熔断器。完整配置：

```yaml
resilience4j.circuitbreaker:
  instances:
    pose-service-cb:                    # Market → Pose
      slidingWindowSize: 100            # 计数窗口：最近 100 次调用
      slidingWindowType: COUNT_BASED
      minimumNumberOfCalls: 10          # 最少 10 次才判定
      failureRateThreshold: 50          # 失败率 ≥ 50% → OPEN
      slowCallRateThreshold: 100        # 慢调用率 ≥ 100% → OPEN
      slowCallDurationThreshold: 2s     # 调用耗时 > 2s 计为慢调用
      waitDurationInOpenState: 10s      # OPEN 停留 10s 后转 HALF_OPEN
      permittedNumberOfCallsInHalfOpenState: 5   # 半开放行 5 次探测
      automaticTransitionFromOpenToHalfOpen: true
      recordExceptions: [ java.net.SocketTimeoutException,
                          com.smartpose.common.exception.UpstreamTimeoutException,      # 1002
                          com.smartpose.common.exception.ServiceUnavailableException ]  # 1001
      ignoreExceptions: [ com.smartpose.common.exception.ResourceNotFoundException ]
```

### 5.2 按依赖划分熔断器

| 熔断器实例 | 保护调用 | 慢调用阈值 | 失败率阈值 | 半开探测 | 降级策略 |
|------------|----------|------------|------------|----------|----------|
| `auth-cb` | 网关 → Auth 验证 | 2s | 50% | 5 | 返回 401，引导重新登录 |
| `pose-service-cb` | Market → Pose 解锁 | 5s | 50% | 5 | 订单标记"待解锁"，Kafka 异步补偿 |
| `user-service-cb` | Sync → User 用户信息 | 3s | 50% | 5 | 使用本地缓存用户快照（兜底数据） |
| `payment-gateway-cb` | Market → Stripe/PayPal | 8s | 30% | 3 | 订单置 `pending`，禁止自动重试，进入对账 |
| `redis-cb` | 全部 → Redis | 500ms | 50% | 5 | 缓存未命中降级直查 DB |
| `es-cb` | Pose → Elasticsearch | 3s | 50% | 5 | 降级为 PostgreSQL 模糊查询 |

### 5.3 降级策略

| 降级策略 | 适用场景 | 说明 |
|----------|----------|------|
| **返回兜底数据** | 用户信息、姿势详情等只读 | 返回本地缓存/默认值，响应头带 `X-Degraded: true` |
| **降级文案** | 搜索、推荐 | 返回热门姿势列表替代个性化结果，前端提示"内容可能不完整" |
| **排队** | 订单解锁、提现 | 失败写入 Kafka 待办主题，依赖恢复后异步补偿（配合事件驱动 Section 3.2） |
| **拒绝服务** | 支付、同步冲突 | 直接返回明确错误码（1001/1002），不做数据猜测 |

**降级响应示例**：

```json
{
  "code": 1001,
  "message": "服务暂时不可用，请稍后重试",
  "error_type": "service_unavailable",
  "request_id": "req_abc123",
  "timestamp": 1724256000000
}
```

---

## 6. 舱壁隔离

### 6.1 Bulkhead 配置

舱壁（Bulkhead）将不同依赖的资源池相互隔离，防止单个慢依赖耗尽全部线程。Resilience4j 提供两种模式：

| 模式 | 适用场景 | 核心参数 |
|------|----------|----------|
| **信号量舱壁 (SemaphoreBulkhead)** | IO 轻量、高并发读（Redis、内存计算） | `maxConcurrentCalls`、`maxWaitDuration` |
| **线程池舱壁 (ThreadPoolBulkhead)** | IO 重、跨网络调用（数据库、外部服务） | `maxThreadPoolSize`、`coreThreadPoolSize`、`queueCapacity` |

**Bulkhead 配置示例**：

```yaml
resilience4j.bulkhead:
  instances:
    db-bulkhead:                      # 信号量舱壁
      maxConcurrentCalls: 20
      maxWaitDuration: 3s             # 超过并发立刻失败（配合 2.3 DB 等待超时）
    pose-service-bulkhead:
      maxConcurrentCalls: 10
      maxWaitDuration: 1s
resilience4j.thread-pool-bulkhead:
  instances:
    external-http-bulkhead:           # 线程池舱壁
      maxThreadPoolSize: 16
      coreThreadPoolSize: 8
      queueCapacity: 50
```

### 6.2 依赖隔离映射

| 依赖组 | 舱壁 | 容量 | 隔离目标 |
|--------|------|------|----------|
| 数据库 (PostgreSQL) | 线程池舱壁 | 16 线程 | 慢 SQL 不阻塞服务间调用 |
| 缓存 (Redis) | 信号量舱壁 | 50 并发 | 缓存抖动不占用 HTTP 线程 |
| 外部支付网关 | 线程池舱壁 | 8 线程 | 支付超时不拖垮订单处理 |
| 服务间调用 (内部 REST) | 信号量舱壁 | 100 并发 | 配合熔断器双层保护 |

### 6.3 线程池饱和与拒绝策略

- 业务线程池遵循 [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) Section 2.2 标准（IO 池 20/100、队列 200），**有界队列 + 明确拒绝策略**；饱和时采用 `CallerRunsPolicyWithLog` **回退调用方线程执行 + WARN 日志**（见该文档 Section 3.1），不静默丢弃任务。
- 舱壁已满 / 线程池拒绝时，调用方按 `1001 service_unavailable` 快速失败，不再加入重试队列，防止任务堆积放大负载。

---

## 7. 端侧策略

### 7.1 移动端请求超时

移动端（React Native + 端侧 AI 引擎）网络超时按接口类型分层：

| 接口类型 | 连接超时 | 读取超时 | 说明 |
|----------|----------|----------|------|
| 认证 / 用户信息 | 5s | 10s | 与网关 10s 读超时匹配 |
| 姿势列表 / 详情 | 5s | 10s | 可降级为本地缓存 |
| 同步上传 / 下载 | 5s | 20s | 批量训练记录 |
| 离线包下载 | 5s | 见 Section 3.1 | CDN 直连，独立超时模型 |
| 支付流程 | 5s | 15s | 支付结果以服务端回调为准 |
| 预测 / 推荐 | 5s | 8s | 失败降级为本地规则推荐 |

### 7.2 移动端重试策略

| 场景 | 策略 |
|------|------|
| 普通 API 调用 | 指数退避 + 全抖动，最多 2 次重试（见 4.2 参数表） |
| 写操作 | 重试必须复用同一 `X-Idempotency-Key` |
| 401 Token 过期 | 先刷新 Token（过期前 5 分钟预刷新，见 Edge-Cloud-Protocol-Specs Section 3.3），再重试 1 次 |
| 离线训练记录同步 | 进入离线队列，后台指数退避重试，最大 5 次，失败进入次日重放窗口 |
| 网络切换 | 监听网络恢复事件触发队列重放，加 0~30s 随机首跳延迟 |

### 7.3 下载超时与断点续传

- 移动端按 Section 3.1/3.2 实施分片下载、断点续传与 URL 有效期管理；下载失败在本地持久化进度，前台切后台/杀进程后恢复续传，**不整包重下**。
- CDN URL 剩余有效期不足 60s 时，先调用 `GET /api/v1/poses/{id}/offline-pack` 重新申请。

### 7.4 WebSocket 心跳超时

- 心跳间隔 **30s**（[Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 6.4），服务端响应 `heartbeat_ack`；客户端连续 **2 次未收到 `heartbeat_ack`（即 60s 无响应）**判定连接失效并主动断开。
- 断开后指数退避重连：1s → 2s → 4s，最大 30s，重连成功恢复 `ws_session`；恢复后基于 `last_sync_timestamp` 增量补齐错过消息。

---

## 8. 熔断与 SLO 联动

### 8.1 错误预算

可用性目标 **≥ 99.9%**（[Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1 / [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md)）：

| 周期 | 错误预算 | 用途 |
|------|----------|------|
| 月度 | 约 43.8 分钟 | 允许的累计不可用时间 |
| 周度 | 约 10.1 分钟 | 滚动告警窗口 |
| 日度 | 约 86 秒 | 快速失败/降级决策的时间窗口 |

### 8.2 快速失败对 P99 的影响

- **无熔断**：依赖故障时请求全部阻塞等待超时（2~10s），P99 被慢请求推高，违反 P99 < 500ms。
- **快速失败**：熔断打开后请求毫秒级返回降级响应，P99 保持达标，代价是错误率短期升高——消耗错误预算换取延迟预算。
- 判定：当 **错误率消耗周度错误预算 > 50%** 或 **P99 > 500ms 持续 5 分钟**，触发 Section 9 告警并评估扩容（见 Deployment-And-Resource-Limits Section 7 容量演进）。

### 8.3 容量规划联动

| 场景 | 处置 |
|------|------|
| 熔断器频繁 OPEN（错误率 > 50%） | 判定依赖容量不足，走紧急扩容流程（Deployment-And-Resource-Limits Section 7.3） |
| 熔断半开探测失败率持续高 | 延长 `waitDurationInOpenState`，抑制重试并通知 SRE |
| 多 AZ 故障转移 | 熔断器按 AZ 维度隔离，跨 AZ 调用失败不触发全局熔断（见 Disaster-Recovery-And-MultiAZ Section 3.1） |

---

## 9. 监控与告警

### 9.1 熔断器状态指标

Resilience4j 指标（经 Micrometer → Prometheus 暴露）：

| 指标 | 说明 | 关注点 |
|------|------|--------|
| `resilience4j_circuitbreaker_state` | 熔断器状态（CLOSED/OPEN/HALF_OPEN） | 任一 OPEN 即关注 |
| `resilience4j_circuitbreaker_calls` | 调用分类计数（success/failure/ignored） | 失败率变化趋势 |
| `resilience4j_circuitbreaker_not_permitted_calls` | 熔断期间被拒绝的调用数 | 反映降级流量 |
| `resilience4j_retry_calls` | 重试调用计数（successful/abandoned） | 重试风暴信号 |
| `http_server_requests_seconds` | 网关/服务延迟分位（P50/P95/P99） | P99 > 500ms 告警 |

### 9.2 告警阈值

| 告警项 | 阈值 | 级别 | 动作 |
|--------|------|------|------|
| 熔断器状态 = OPEN | 任一依赖 | P1 | 立即调查依赖故障，评估降级/扩容 |
| 半开探测失败率 | > 50% | P2 | 延长 OPEN 停留时间，排查根因 |
| 被熔断拒绝调用 (`not_permitted`) | > 5 次/分钟 持续 5 分钟 | P2 | 确认降级生效，用户提示是否到位 |
| 重试放弃 (`abandoned`) | > 100 次/分钟 | P2 | 检查重试参数是否放大故障 |
| 重试次数 | > 正常基线 × 3 持续 10 分钟 | P2 | 疑似重试风暴，启用全局重试配额 |
| 超时率 (1002/504) | > 5% 持续 5 分钟 | P1 | 配合 P99 告警评估扩容 |
| 服务错误率 (1001/5xx) | > 1% 持续 10 分钟 | P1 | 消耗错误预算，进入 SLO 联动流程 |
| 下载失败率（CDN） | > 10% | P2 | 检查 CDN 配置与分片策略 |

---

## 10. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建，定义超时/重试/熔断/舱壁/端侧/SLO 联动策略 | Operations Team |

---

*本文档是 SmartPose 超时、重试与熔断策略的权威定义，端云协议与错误码请参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 2.4（错误码体系）和 Section 5.1（离线包下载），服务间超时基线请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 3.1（服务间同步超时），线程池与拒绝策略请参考 [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) Section 3.1（线程池拒绝策略），延迟目标请参考 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1（各API延迟目标），容灾与故障恢复请参考 [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) Section 3.1（多AZ部署），容量规划请参考 [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) Section 7（容量规划）。*
