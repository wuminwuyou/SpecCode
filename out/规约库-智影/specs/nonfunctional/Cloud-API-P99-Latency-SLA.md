# SmartPose - 非功能需求：云 API P99 延迟 SLA

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Vision-and-Business-Goals](../01-PROD/Vision-and-Business-Goals.md) — Section 9.3 (技术健康指标: 云 API P99 < 500ms)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2.1 (API Gateway 路由/限流/超时), Section 3.1 (服务间同步超时), Section 4.2 (指标采集与告警阈值)
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 2.3 (响应格式), Section 2.4 (错误码体系), Section 4 (资源 API 端点)
- [Edge-Inference-Latency-Targets](./Edge-Inference-Latency-Targets.md) — Section 2 (端侧延迟目标), Section 7.3 (端云分界)
- [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) — Section 6 (线程池指标与告警阈值)
- [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) — Section 2.1 (网关超时), Section 8 (熔断与 SLO 联动)
- [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) — Section 4.1 (配置总表), Section 7 (容量规划)
- [Prometheus-Grafana-Metrics](../04-OPER/Prometheus-Grafana-Metrics.md) — Section 5.2 (应用告警), Section 8 (SLO 与错误预算)
- [Disaster-Recovery-And-MultiAZ](./Disaster-Recovery-And-MultiAZ.md) — Section 3.1 (多AZ部署), Section 4.2 (故障恢复时间目标)
- [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) — Section 4 (测试场景设计)
- [Integration-And-Contract-Testing](../05-QUAL/Integration-And-Contract-Testing.md) — Section 4 (接口契约一致性)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端 **云 API P99 延迟服务水平协议（SLA）**，是云端接口性能验收的权威基线，确保：

- 云 API P99 < 500ms（Vision §9.3 技术健康指标）在**滚动 30 天窗口**内持续达标
- 系统可用性 ≥ 99.9% 与延迟目标联动，延迟预算与错误预算可互相折算
- 每个端点族的延迟预算可分解、可度量、可回归，杜绝"整体达标、局部失控"
- 端侧实时路径与云端非实时路径边界清晰，避免性能目标混为一谈

> **权威基线**：本文档 Section 3.1（各API延迟目标）为云端 P99 目标的唯一权威来源，被 Cloud-Backend-Microservices §4.2、Prometheus-Grafana-Metrics §8、Timeout-Retry-CircuitBreaker §1.1 等文档引用。

### 1.2 SLO 分层结构

云 API P99 SLA 采用**三层递进分解**，上层预算约束下层：

```
第 1 层  端到端云 API P99 < 500ms（全网关聚合，Vision §9.3）
    │ 分配 ↓
第 2 层  各端点族目标 P99（认证 300ms / 姿势详情 350ms / 购买 800ms … 见 3.1）
    │ 分解 ↓
第 3 层  服务内处理预算（网关转发 + Controller + Service + DB/Redis + 序列化，见 4.1）
```

| 层级 | 度量对象 | 度量位置 | 窗口 |
|------|----------|----------|------|
| 第 1 层 | 全网关聚合 P99 | API Gateway（入站侧） | 滚动 30 天 |
| 第 2 层 | 单端点族 / 单接口 P99 | API Gateway（按 `uri` 归一化模板） | 5 分钟滚动 / 30 天 |
| 第 3 层 | 服务内各阶段耗时 | 微服务（Micrometer + Jaeger） | 压测期 / 排障 |

> 端到端 500ms 是**权威上限**；第 2 层中部分端点（如市场购买 800ms）单独超出 500ms，但通过端点加权不影响全网关 P99，同时购买接口的用户等待在支付网关耗时中可接受。

### 1.3 与端侧延迟的分界

端侧推理延迟（P95 < 50ms、端到端交互预算 < 100ms）由 [Edge-Inference-Latency-Targets](./Edge-Inference-Latency-Targets.md) Section 2 定义，归属**实时路径**；云端 API 归属**非实时 / 半实时路径**。分界规则：

| 能力 | 归属 | 延迟目标 | 原因 |
|------|------|----------|------|
| 骨架关键点检测 / 实时匹配 / 基础纠错 | 端侧 | P95 < 50ms | 隐私（原始帧不出设备）+ 实时交互 |
| 姿势库列表/详情、同步、市场交易、搜索 | 云端 | P99 < 500ms（见 3.1） | 无实时性要求，允许网络往返 |
| 高级姿势校准、个性化分析、创作者报表 | 云端 | P99 < 500ms | 大数据量聚合，非交互路径 |

> 原始视频流永不上传（Privacy-OnDevice-Camera-Policy §3.1）；云端仅通过 Sync Service 的 `training.completed` 事件与脱敏训练记录间接参与训练数据链路，端侧推理延迟不进入本文档 P99 度量。

## 2. 延迟模型

### 2.1 端到端路径分解

云 API 请求的完整延迟路径（以姿势详情为例）：

```
[移动端] ──RTT1──▶ [API Gateway] ──认证(RTT2)──▶ [Auth Service]
                      │                                │ Redis
                      ▼
              [Pose Service]
                ├─▶ [Redis 缓存]（命中直接返回）
                └─▶ [PostgreSQL]（未命中，含 N+1 风险点）
                      │ └─▶ [User Service]（创作者信息回填，≤2s 超时）
                      ▼
              [序列化 + 响应体] ── RTT1 ──▶ [移动端] ◀── 响应返回
```

### 2.2 延迟构成与预算占比

| 延迟构成 | 典型耗时 (P99) | 占比 | 可控性 |
|----------|----------------|------|--------|
| 网络 RTT（客户端 ↔ 网关） | 20~60ms（公网 4G/5G） | 5%~12% | 低（移动网络决定） |
| 网关转发（路由 + JWT 校验 + 限流） | 5~15ms | 1%~3% | 高 |
| 服务处理（Controller→Service 业务逻辑） | 10~50ms | 2%~10% | 高 |
| 依赖调用（DB 查询 / Redis / ES / 服务间） | 30~200ms（缓存未命中为主） | 30%~60% | 中（优化空间最大） |
| 排队延迟（线程池 / 连接池 / GC） | 5~100ms | 1%~20% | 中（负载相关） |
| 序列化（JSON） | 3~10ms | 1%~3% | 高（GZIP / 字段裁剪） |

**预算分配原则**：

- **依赖调用占大头**：缓存未命中的 DB 查询与跨服务调用是 P99 长尾主要来源，优化优先级最高（见 Section 4）。
- **排队延迟随负载恶化**：CPU 分配率 > 70%、IO 队列 > 75% 时排队延迟非线性上升，须联动 HPA 扩容（见 Section 6）。
- **服务间调用严格受限**：单次同步调用总预算 ≤ 5s，串行链路 ≤ 2 跳，超出改 Kafka 异步事件（Timeout-Retry-CircuitBreaker §2.2）。
## 3. 各 API 延迟目标

### 3.1 各API延迟目标

以下按端点族定义云 API 的 P99 目标。**目标 P99** 为该端点族在滚动 30 天窗口内的验收线；**硬超时**为该请求在网关层允许的最大处理时长（超时返回 `1002 upstream_timeout` / 504，见 Edge-Cloud-Protocol-Specs §2.4）；**关键路径**列出决定该接口 P99 的主链路环节。

| 端点族 | 代表端点 | 目标 P99 | 硬超时 | 关键路径 |
|--------|----------|----------|--------|----------|
| **认证** | `POST /auth/login`、`POST /auth/refresh` | **300ms** | 2s | 凭证校验 + JWT 签发 + Redis Session（网关→Auth 2s 超时） |
| **用户** | `GET /users/me`、`PUT /users/me` | **300ms** | 2s | JWT 解析 + 用户表查询（DB/Redis） |
| **姿势库·列表** | `GET /poses`（分页+过滤） | **400ms** | 3s | 分页查询 + 条件过滤 + 列表投影（含 ES 回退） |
| **姿势库·详情** | `GET /poses/{id}` | 缓存命中 **100ms** / 未命中 **350ms** | 3s | Redis 命中直返；未命中走 DB + 创作者信息回填（Pose→User 2s 超时） |
| **姿势库·搜索** | `GET /poses/search` | **450ms** | 3s | Elasticsearch 全文检索（ES 读超时 3s）+ 结果排序 |
| **市场·首页/详情** | `GET /market/poses`、`GET /market/poses/{id}` | **400ms** | 3s | 推荐/热门聚合 + Redis 价格缓存（TTL 10min） |
| **市场·购买** | `POST /market/poses/{id}/purchase` | **800ms**（含支付网关） | 15s | 订单创建 + Stripe/PayPal 调用（8s 超时）+ Saga 解锁 |
| **市场·订单/评价/提现** | `GET /market/orders`、`POST /market/.../reviews` | **500ms** | 3s | 订单查询 + 评价写入（幂等键防重） |
| **同步·上传/下载** | `POST /sync/upload`、`GET /sync/download` | **500ms** | 5s | 批量写入 + 冲突检测（Sync→User 3s 超时） |
| **同步·状态/冲突** | `GET /sync/status`、`GET /sync/conflicts` | **400ms** | 3s | 同步状态查询 + 冲突列表 |
| **分析** | `GET /analytics/**`（训练洞察/排行） | **600ms** | 3s | ClickHouse 聚合查询（物化视图） |
| **通知** | 通知列表 / 设置 | **400ms** | 3s | 事件入队（异步，不阻塞主链路） |
| **管理后台** | `GET /admin/**`、举报/提现列表 | **800ms** | 3s | 复杂聚合 + 跨表 join（低并发，可放宽） |
| **批量类（豁免）** | `GET /poses/{id}/offline-pack`、批量导入 | **2000ms**（见 Section 8） | 10s | 离线包 URL 申请（异步打包）/ 批量写入 |

**目标达成判断规则**：

| 规则 ID | 判定 | 通过标准 |
|---------|------|----------|
| L-1 | 全网关聚合 P99（滚动 30 天） | < 500ms |
| L-2 | 单端点族 P99（5 分钟滚动窗口） | < 3.1 表中对应目标 |
| L-3 | 缓存未命中详情 P99 | < 350ms，且缓存命中率 ≥ 90%（见 4.2） |
| L-4 | 压测峰值场景 P99 | 不超过目标 P99（见 Section 7） |
| L-5 | 错误响应不进入延迟 SLO 度量 | 4xx/5xx 不计入 P99（见 3.2 口径） |

### 3.2 分位数与口径

**分位数定义**：

| 分位数 | 含义 | 测量窗口 | 用途 |
|--------|------|----------|------|
| P50 | 中位延迟 | 5 分钟滚动 | 典型体验基线 |
| P95 | 近端长尾 | 5 分钟滚动 | 早期劣化信号（> 500ms 告警） |
| P99 | **SLO 验收线** | 5 分钟滚动 + 30 天汇总 | 长尾用户可感知的最差体验 |

**口径约定**：

| 口径项 | 规则 |
|--------|------|
| 延迟采样 | `http_server_requests_seconds_bucket` 直方图（0.05~10s 分桶，`percentiles-histogram: true`），Prometheus 15s 抓取 |
| P99 计算 | `histogram_quantile(0.99, sum by (le) (rate(http_server_requests_seconds_bucket[5m])))` |
| `uri` 归一化 | `/poses/{id}` → 路径模板，动态 ID 不得分裂时序（Prometheus-Grafana-Metrics §4.4） |
| 统计口径 | **服务端（网关入站）**为权威口径；客户端测量仅用于体验监控，两者差异（网络 RTT）用于预算校验 |
| 采样率 | 直方图全量采集；Jaeger 链路采样 10%（压测期可调至 50%）用于归因，不影响延迟统计 |
| 排除项 | 4xx 客户端错误、`1002 upstream_timeout` 之后的降级响应不计入 P99；5xx 计入可用性 SLO |
| 长尾治理 | 单请求超时即触发硬超时返回，不等待更长，防 P99 被慢请求无限推高 |

> **客户端 vs 服务端口径**：客户端感知延迟 = 服务端 P99 + 公网 RTT（20~60ms）。设计上为公网 RTT 预留预算，保证客户端 P99 亦在用户可接受范围（移动端读超时 10s 兜底，见 Timeout-Retry-CircuitBreaker §7.1）。

## 4. 服务内延迟分解与优化

### 4.1 单服务处理预算表

以姿势详情（缓存未命中 350ms 目标）为例，服务内各阶段预算：

| 阶段 | 预算 | 占比 | 说明 |
|------|------|------|------|
| 网关转发（路由 + JWT 校验 + 限流） | 10ms | 3% | Spring Cloud Gateway，事件驱动 |
| Controller 参数解析 / 校验 | 5ms | 1% | 校验失败快速返回（3001） |
| Service 业务逻辑 | 20ms | 6% | 权限检查、DTO 组装 |
| DB 查询（缓存未命中） | 150ms | 43% | 主查询 + 关联查询（N+1 治理见 4.2） |
| Redis 读取（缓存命中路径） | 5ms | — | 命中时替代 DB 主查询 |
| 服务间调用（创作者信息回填） | 80ms | 23% | Pose→User 单跳，2s 超时兜底 |
| 序列化 + 响应组装 | 10ms | 3% | GZIP（>10KB）+ `fields` 字段裁剪 |
| **服务内合计** | **~275ms** | — | 剩余 ~75ms 预算给公网 RTT 与排队抖动 |

**预算约束**：

- **服务内 P99 合计必须 < 端点目标 - 50ms 余量**，为公网 RTT 与瞬时排队保留缓冲。
- 任一端点实际 P99 超过服务内预算时，按 4.2 优先排查依赖调用（DB/Redis/ES/服务间），其次排查线程池排队（Section 6 联动）。
- 串行调用 ≤ 2 跳；超出改异步事件，禁止以"增大超时"掩盖设计缺陷（Timeout-Retry-CircuitBreaker §2.2）。

### 4.2 慢查询优化

慢查询是 P99 长尾的第一成因。本节定义云端数据库与缓存的优化标准（DB 超时基线 PostgreSQL 连接 2s / 执行 3s，见 Timeout-Retry-CircuitBreaker §2.3）。

**SQL 慢查询识别**：

| 识别手段 | 配置 / 阈值 | 说明 |
|----------|-------------|------|
| PostgreSQL 慢查询日志 | `log_min_duration_statement = 200ms` | 记录执行计划与耗时 |
| `pg_stat_statements` | 每 5 分钟快照 | 按总耗时/调用次数排序，识别高频慢 SQL |
| HikariCP 指标 | `hikaricp_connections_pending > 20` | 连接池饱和信号，联动 P99 劣化 |
| Prometheus 关联 | `SlowP95Latency` 告警联动 | P95 > 500ms 时切入慢查询排查（Prometheus §5.2） |

**索引策略**：

| 策略 | 示例 | 目标 |
|------|------|------|
| 覆盖索引 | `(type, difficulty, status) INCLUDE (name, thumbnail_url)` | 列表页避免回表 |
| 组合索引顺序 | 等值列在前、范围列在后 | `(type, difficulty)` 优于 `(difficulty, type)` |
| 排序索引 | `usage_count DESC, created_at DESC` | 热门排序免 filesort |
| 外键索引 | `pose_assets(pose_id)`、`pose_tag_relations(pose_id)` | 防关联查询全表扫描 |

**Redis 缓存命中率目标**：

| 缓存对象 | TTL | 命中率目标 | 未命中策略 |
|----------|-----|------------|------------|
| 姿势详情（热门） | 1h | ≥ 90% | 直查 DB + 缓存回填，防缓存击穿（单飞） |
| 市场姿势价格 | 10min | ≥ 95% | Redis 失败快速降级直查 DB（`redis-cb` 熔断） |
| 用户 Session | 24h | — | 缓存不可用降级直查用户表 |

> 命中率连续 30 分钟 < 90% 触发告警，排查缓存穿透 / 击穿 / 雪崩与 TTL 是否过短。

**N+1 查询治理**：

| 治理项 | 手段 | 预期收益 |
|--------|------|----------|
| 列表接口 N+1 | `@EntityGraph` / `JOIN FETCH` 预加载创作者与标签 | 列表接口延迟 -60% |
| 批量主键查询 | `WHERE id IN (...)` 替代逐条 `findById` | 详情批量回填延迟 -50% |
| 关联表聚合 | 冗余统计字段（`view_count` 等）替代实时聚合 | 避免长尾聚合查询 |
| 逐条写循环 | JPA `saveAll` / JDBC batch 替代循环单条 | 批量写耗时 -70% |

**分页优化**：

| 场景 | 手段 | 说明 |
|------|------|------|
| 深分页（page > 100） | **Keyset / 游标分页**：`WHERE usage_count < ? ORDER BY usage_count DESC LIMIT 20` | 避免 OFFSET 深扫，延迟稳定 |
| 常规分页 | 覆盖索引 + `LIMIT` 提前截断 | `limit` 最大 100（Edge-Cloud-Protocol-Specs §4.1） |
| 全文搜索分页 | ES `search_after` 游标 | 替代 `from + size` 深翻页 |
| 前端交互 | 首屏 20 条 + 增量加载 | 降低单请求数据量 |

### 4.3 异步化与并行调用

异步化将非关键路径从请求主链路摘除，直接压缩 P99 尾部：

| 手段 | 适用场景 | 参照 |
|------|----------|------|
| `@Async` 事件发布 | 姿势更新、订单完成、训练完成通知 | Thread-Pool-And-Async-Constraint §4.1 |
| `CompletableFuture` 并行聚合 | 姿势详情 = 主查询 + 创作者 + 评价 并行拉取 | Thread-Pool-And-Async-Constraint §4.2 |
| Kafka 事件解耦 | 跨服务状态传播（`order.completed` → Sync/Analytics/Notification） | Cloud-Backend-Microservices §3.2 |
| 离线任务队列 | 离线包打包、批量导入（不进请求主链路） | Section 8 豁免清单 |

**约束**：

- IO 线程池 20/100、队列 200；队列 > 75%（150）WARN、> 95%（190）CRITICAL（Thread-Pool-And-Async-Constraint §6.2）。
- 异步任务不得阻塞主请求线程；`CompletableFuture` 必须指定线程池，禁止默认 `ForkJoinPool.commonPool()`。
- 饱和回退 `CallerRunsPolicyWithLog` 仅在异常时发生，正常流量下排队延迟目标 < 100ms。
## 5. SLO 治理

### 5.1 SLO 定义与错误预算计算表

| SLO | 目标 | 窗口 | 度量来源 |
|-----|------|------|----------|
| **可用性** | ≥ 99.9%（错误率 ≤ 0.1%） | 滚动 30 天 | `http_server_requests_seconds_count{status=~"5.."}` |
| **云 API P99 延迟** | P99 < 500ms（全网关） | 滚动 30 天 | `histogram_quantile(0.99, ...)` |
| **单端点 P99** | 见 Section 3.1 各端点目标 | 滚动 30 天 | 按 `uri` 模板分桶 |

**错误预算计算**：

| 周期 | 可用性 99.9% 错误预算 | 延迟 SLO 预算口径 |
|------|------------------------|-------------------|
| 月度 | 0.1% × 30d ≈ **43.2 分钟** | 每 5 分钟采样桶内 P99 < 500ms 的比例 ≥ 99.9% |
| 周度 | ≈ **10.1 分钟** | 滚动窗口同比例 |
| 日度 | ≈ **86 秒** | 快速失败 / 降级决策的时间窗口 |

> 与 Timeout-Retry-CircuitBreaker §8.1 的 43.8 分钟（按 30.4 天月计）口径一致；延迟与可用性两个 SLO 共享同一错误预算，超时/熔断以错误换取延迟（见 5.3）。

### 5.2 燃烧率告警

燃烧率告警引用 [Prometheus-Grafana-Metrics](../04-OPER/Prometheus-Grafana-Metrics.md) Section 8.3 的多窗口多重告警模型，对可用性 SLO 生效：

| 燃烧率 | 窗口 | 累计消耗错误预算 | severity | 动作 |
|--------|------|------------------|----------|------|
| ≥ 14.4 | 5m（1h 复核） | ≥ 2%（1h） | critical | 页面告警，立即响应 |
| ≥ 6 | 1h（6h 复核） | ≥ 25%（6h） | critical | 发布冻结，回滚最近变更 |
| ≥ 3 | 1h / 6h | — | warning | 关注，评估扩容 |
| ≥ 1 | 3d | — | info | 长期慢速消耗提醒 |

```promql
# 燃烧率 14.4×，5 分钟窗口（延迟 P99 同理替换为直方图表达式）
sum(rate(http_server_requests_seconds_count{status=~"5.."}[5m]))
  / (sum(rate(http_server_requests_seconds_count[5m])) * 0.001) > 14.4
```

**延迟 SLO 专用告警**（与燃烧率告警并行）：

```promql
# P99 延迟 > 500ms（第 1 层全网关，持续 5 分钟）
histogram_quantile(0.99,
  sum by (le) (rate(http_server_requests_seconds_bucket[5m]))) > 0.5

# P99 延迟 > 1s（第 3 层服务级，critical 基线，Cloud-Backend-Microservices §4.2）
histogram_quantile(0.99,
  sum by (service, le) (rate(http_server_requests_seconds_bucket[5m]))) > 1
```

### 5.3 超时/重试/熔断对 P99 的影响与快速失败

超时、重试与熔断（Timeout-Retry-CircuitBreaker §2、§4、§5）直接影响 P99 形态：

| 机制 | 对 P99 的影响 | 正确姿势 |
|------|---------------|----------|
| **无熔断** | 依赖故障时请求阻塞至 2~10s，P99 被推高数倍 | 必须配置熔断器（`auth-cb`/`pose-service-cb` 等） |
| **快速失败** | 熔断 OPEN 后毫秒级返回降级响应，P99 达标，代价是错误率短期升高 | 以错误预算换取延迟预算（Section 5.1 折算） |
| **重试** | 重试总耗时（次数 × 退避）必须 ≤ 调用总预算，否则延迟反超 P99 | 遵守 Section 4.2 参数表；重试成功不计入 P99 统计 |
| **超时自洽** | 调用方超时 < 被调用方超时 < 网关读超时 10s | 超时在源头生效，防止重试语义错乱 |
| **舱壁** | 慢依赖线程被隔离，不拖垮其他请求 | 数据库/支付网关/Redis 分别隔离（§6） |

**判定规则**：

- 错误率消耗周度错误预算 > 50%，或 P99 > 500ms 持续 5 分钟 → 触发告警并评估扩容（Timeout-Retry-CircuitBreaker §8.2）。
- 超时映射 `1002 upstream_timeout` (504) 计入可用性错误预算，**不计入 P99 延迟 SLO**，避免"失败豁免"被滥用。

### 5.4 治理流程

| 环节 | 触发 | 责任人 | 动作 |
|------|------|--------|------|
| **目标评审** | 每季度 / 端点能力变更 | 架构 + 后端负责人 | 复核 3.1 各端点 P99 目标与业务优先级 |
| **回归测试** | 每次发布（CI 门禁） | 后端负责人 | 跑 Load-And-Stress-Testing-Suite §4 延迟回归用例，P99 劣化 > 15% 阻塞合并 |
| **发布门禁** | 生产发布前 | SRE | 最近 7 天 P99 基线 + 燃烧率 < 3，否则冻结发布 |
| **事故复盘** | 燃烧率 > 6 或 P99 持续超标 | SRE + 后端 | 归因（DB/缓存/依赖/容量），输出改进项并回填回归用例 |
| **SLO 看板** | 持续 | SRE | Grafana SLO 面板监控预算消耗与燃烧率 |
## 6. 容量与资源联动

### 6.1 HPA：延迟作为扩容信号

延迟劣化先于 CPU 饱和出现，P99 是比 CPU 更早的扩容信号。HPA 以延迟为目标与资源指标双信号联动：

```yaml
# HPA 示例（Pose Service）— 延迟 P99 与 CPU 双信号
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
  minReplicas: 2
  maxReplicas: 8
  metrics:
    - type: Object
      object:
        metric:
          name: smartpose_service_p99_latency_seconds
        describedObject:
          apiVersion: v1
          kind: Service
          name: pose-service
        target:
          type: Value
          value: 0.35            # 目标 P99 350ms
    - type: Resource
      resource:
        name: cpu
        target:
          type: Utilization
          averageUtilization: 70 # 容量分配率 70% 扩容预警线
```

**扩缩容规则**：

| 触发 | 动作 | 依据 |
|------|------|------|
| 任一服务 P99 > 目标值持续 5 分钟 | 扩容副本（每 2 副本一批） | 6.1 HPA 延迟信号 |
| CPU 分配率 > 70%（15 分钟） | 扩容评估（24h 内完成节点池扩容） | Deployment-And-Resource-Limits §7.3 |
| HPA 达 Max 且错误率上升 | 紧急扩容：扩容节点池 + 临时提升 Max | §7.3 紧急扩容 |
| 分配率 < 40% 持续 7 天 | 回缩治理，回收资源 | §7.3 回缩治理 |
| 任一服务 P99 达标但队列 > 95% | 线程池阻塞，优先排查慢查询（4.2）而非扩容 | Thread-Pool-And-Async-Constraint §6.2 |

### 6.2 节点/资源与 P99 的关系

| 资源维度 | 与 P99 的关系 | 阈值联动 |
|----------|---------------|----------|
| CPU 分配率 | > 70% 后排队延迟非线性上升，P99 恶化 | WARN 70% / CRITICAL 80% |
| 内存分配率 | > 85% OOM 风险，触发重启与长尾 | WARN 80% / CRITICAL 85% |
| IO 线程池队列 | > 75% 排队延迟可见，> 95% 请求退化 | 150 / 190（Thread-Pool §6.2） |
| HikariCP pending | 连接等待 > 3s 直接超时 | > 20 告警 |
| GC 停顿 | STW 超过 200ms 会推高 P99 尾部 | `jvm_gc_pause_seconds` 监控 |

**容量基线**（来自压测标定，Deployment-And-Resource-Limits §7.1 / Prometheus-Grafana-Metrics §9.2）：

```
日常峰值 QPS（全网关）: 8,000 req/s
单副本处理能力        : ~2,000 req/s（P95 < 100ms）
峰值（双 11 × 3）     : 24,000 req/s → ~12 副本，HPA Max 8 → 触发网关限流保护
目标 CPU 分配率        : ≤ 70%（扩容预警）
目标内存分配率          : ≤ 80%
```

> 单副本处理能力标定隐含 P95 < 100ms；若单副本 P95 劣化至 > 200ms，即使 QPS 未到峰值，也应先排查慢查询与依赖再扩容，避免"扩容掩盖性能缺陷"。

## 7. 压测验证

压测执行规范见 [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) Section 4（测试场景设计）。本文档定义其与 P99 SLA 的验收标准。

### 7.1 验收标准

| 场景 | 压测条件 | P99 验收线 | 附加判定 |
|------|----------|------------|----------|
| 日常峰值 | 8,000 req/s，混合端点比例 | 各端点 ≤ 3.1 目标 P99 | 错误率 ≤ 5%，无 5xx 系统错误 |
| 峰值放大（×3） | 24,000 req/s | 全网关 P99 < 500ms | 触发限流保护后仍可用 |
| 缓存击穿模拟 | 清空 Redis 后全量回填 | 未命中详情 P99 < 350ms | 防击穿单飞生效，无雪崩 |
| 慢查询注入 | 人为注入 200ms 慢 SQL | 单服务 P99 < 1s | 熔断 / 超时兜底生效 |
| 依赖故障演练 | 停用 User Service | 详情 P99 < 500ms | 熔断快速失败 + 兜底数据 |

### 7.2 回归基线

- 压测产出的容量基线与 P99 基线回填 Prometheus **记录规则**（`smartpose:service_capacity_max`、`smartpose:service_p99_baseline`），供 Grafana 与发布门禁对照。
- 每次发布（含 DB 结构、索引、缓存策略、依赖调用变更）必须运行延迟回归：**P99 劣化 > 15% 告警，> 30% 不通过**（与 Edge-Inference-Latency-Targets §6.2 同口径）。
- 契约层面由 [Integration-And-Contract-Testing](../05-QUAL/Integration-And-Contract-Testing.md) 保证响应结构与字段符合 Edge-Cloud-Protocol-Specs §2.3 格式，压测中不得出现契约破坏导致的 4xx 误判。

## 8. 降级与豁免

### 8.1 P99 豁免清单

以下端点 / 路径因业务性质不适用 3.1 的 P99 预算，豁免但必须给出硬超时上限：

| 路径 | 豁免原因 | 豁免 P99 | 硬超时 | 验收口径 |
|------|----------|----------|--------|----------|
| 离线包下载（CDN 直连） | 数据面流量，两段式超时模型，不占请求主链路 | 不适用 | 连接 5s / 单次读取 30s / 整包 ≤ 15min | 见 Timeout-Retry-CircuitBreaker §3.1 |
| `GET /poses/{id}/offline-pack`（URL 申请） | 异步打包任务，响应仅返回预签名 URL | 2000ms | 10s（网关读超时） | 打包任务队列指标替代 P99 |
| 批量同步（大数据量 upload） | 弱网 / 断点续传，单请求数据量大 | 500ms（常规）/ 豁免大 payload | 20s（移动端读超时） | 按 `payload_size` 分桶统计 |
| 报表 / 数据分析（创作者报表） | ClickHouse 大聚合，非交互路径 | 2000ms | 10s | 异步生成 + 下载 |
| 批量导入 / 后台批处理 | 管理员低频操作 | 5000ms | 30s | 异步任务队列 + 进度回执 |
| WebSocket 实时同步 | 长连接消息，不适用请求-响应 P99 | 心跳 30s 间隔 | 60s 无 ack 断开 | Edge-Cloud-Protocol-Specs §6.4 |

> **豁免不豁免可用性**：豁免路径仍计入可用性 SLO（≥ 99.9%），仅延迟 SLO 放宽；豁免必须显式登记在监控仪表（`uri` 模板打标 `slo_exempt=true`），避免"漏配豁免"或"滥用豁免"。

### 8.2 降级路径与延迟

| 降级策略 | P99 影响 | 响应头 | 参照 |
|----------|----------|--------|------|
| 返回兜底数据（用户/详情） | 毫秒级返回，P99 达标 | `X-Degraded: true` | Timeout-Retry-CircuitBreaker §5.3 |
| 降级文案（搜索/推荐） | 本地热门列表替代 | `X-Degraded: true` | §5.3 |
| 排队（订单解锁/提现） | 请求快速入队返回，Kafka 异步补偿 | 错误码 1001 | §5.3 |
| 拒绝服务（支付/冲突） | 明确错误码，不做数据猜测 | `6001`/`7001` | §5.3 + Edge-Cloud-Protocol-Specs §2.4 |

> 降级响应（含 `1001`/`1002`）不计入延迟 SLO，但计入错误预算；降级流量占比由 `X-Degraded` 标签监控，连续 5 分钟降级 > 30% 触发 P1 告警。

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建，定义云 API P99 SLA、端点延迟目标、慢查询优化与 SLO 治理 | Architecture Team |

---

*本文档是 SmartPose 云 API P99 延迟 SLA 的权威定义，业务目标与技术指标请参考 [Vision-and-Business-Goals](../01-PROD/Vision-and-Business-Goals.md) Section 9.3（技术健康指标），微服务与网关配置请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.1（API Gateway）和 Section 3.1（服务间同步超时），协议与端点请参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 4（资源 API 端点）和 Section 2.4（错误码体系），端侧延迟分界请参考 [Edge-Inference-Latency-Targets](./Edge-Inference-Latency-Targets.md) Section 2（端侧延迟目标），线程池约束请参考 [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) Section 6（线程池指标与告警阈值），超时重试熔断请参考 [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) Section 8（熔断与 SLO 联动），资源与容量请参考 [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) Section 4.1（配置总表）和 Section 7（容量规划），监控告警请参考 [Prometheus-Grafana-Metrics](../04-OPER/Prometheus-Grafana-Metrics.md) Section 5.2（应用告警）和 Section 8（SLO 与错误预算），压测验收请参考 [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) Section 4（测试场景设计），契约一致性请参考 [Integration-And-Contract-Testing](../05-QUAL/Integration-And-Contract-Testing.md) Section 4（接口契约一致性）。*
