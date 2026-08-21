# SmartPose - 质量与安全：负载与压力测试套件

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) — Section 4.1 (配置总表), Section 7 (容量规划), Section 2.1 (staging 环境)
- [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) — Section 3.1 (各API延迟目标), Section 7 (压测验证), Section 5 (SLO 治理)
- [HPA-AutoScaling-Policy](../04-OPER/HPA-AutoScaling-Policy.md) — Section 8 (压测验证), Section 2 (HPA 配置)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2.1 (网关限流), Section 4.2 (指标采集与告警阈值)
- [Prometheus-Grafana-Metrics](../04-OPER/Prometheus-Grafana-Metrics.md) — Section 9 (压测联动), Section 8 (SLO/错误预算), Section 5 (告警规则)
- [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) — Section 2.2 (线程池配置标准), Section 6 (可观测性)
- [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) — Section 5 (熔断), Section 8 (熔断与 SLO 联动)
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 4 (资源 API 端点), Section 2.4 (错误码体系)
- [Integration-And-Contract-Testing](./Integration-And-Contract-Testing.md) — Section 3 (契约测试), Section 5 (端到端测试)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端在 **staging 环境**的负载、压力、稳定性、峰值与容量测试套件，回答四类核心问题：

| 问题 | 验证手段 | 权威依据 |
|------|----------|----------|
| **容量基线是否成立** | 负载测试（0 → 8,000 → 24,000 req/s 阶梯） | Deployment-And-Resource-Limits §7.1 |
| **SLO 是否达标** | 全场景 P99 / 错误率 / 资源分配率度量 | Cloud-API-P99-Latency-SLA §3.1 |
| **HPA 是否生效** | 扩容/缩容时间线与指标曲线对照 | HPA-AutoScaling-Policy §8 |
| **瓶颈在哪里** | 资源与饱和度指标交叉定位（DB/Redis/ES/线程池/网关） | Prometheus-Grafana-Metrics §9 |

> **压测定位**：压测产出**容量基线**与 **P99 基线**，回填 Prometheus 记录规则（`smartpose:service_capacity_max`、`smartpose:service_p99_baseline`），作为 Grafana 容量看板、HPA 决策与发布门禁的对照基准（Cloud-API-P99-Latency-SLA §7.2）。

### 1.2 压测金字塔

五类测试自底向上递进，每层通过后才进入下一层：

```
   ┌──────────────────────────────┐
  /        容量测试（Capacity）     \   标定每服务吞吐上限（发布前 / 季度）
 /   ┌──────────────────────────┐   \
│   /       稳定性测试（Soak）    \   │  30~60 分钟持续，验证内存/GC/连接泄漏
│  /   ┌──────────────────────┐   \  │
│ │   /    峰值/突增测试（Spike）\   │ │  10× 瞬发，验证扩容及时性与限流兜底
│ │  /   ┌──────────────────┐   \  │ │
│ │ │   /   压力测试（Stress） \   │ │ │  超限 30%~50%，寻找拐点
│ │ │  /   ┌──────────────┐   \  │ │ │
│ │ │ │   /  负载测试（Load） \   │ │ │ │  0 → 8,000 → 24,000 req/s 阶梯，SLO 达标
│ │ │ │  / ──────────────  \   │ │ │ │
└─┴─┴─┴─┴──────────────────┴───┴─┴─┴┘
```

| 层级 | 目的 | 典型输入 | 通过后产物 |
|------|------|----------|-----------|
| 负载 | 验证日常峰值 / 新品季峰值下 SLO 达标 | 8,000 → 24,000 req/s | P99 / 错误率 / 分配率基线 |
| 压力 | 找到系统拐点（knee point）与降级边界 | 超限 30%~50% | 拐点 QPS、限流保护生效确认 |
| 峰值/突增 | 验证扩容及时性、限流与熔断不雪崩 | 10× 瞬发（Δt=30s） | HPA 扩容时间线、恢复时间 |
| 稳定性 | 验证长时运行无内存/连接泄漏 | 30~60 分钟持续 | 内存/GC/连接曲线 |
| 容量 | 标定每服务每副本吞吐上限 | 单服务阶梯加压 | `smartpose:service_capacity_max` |

### 1.3 权威基线引用

| 基线项 | 权威值 | 来源 |
|--------|--------|------|
| 日常峰值 QPS（全网关） | 8,000 req/s | Deployment-And-Resource-Limits §7.1 |
| 新品季峰值放大 | × 3 → 24,000 req/s | Deployment-And-Resource-Limits §7.1 |
| 目标 CPU 分配率 | ≤ 70% | Deployment-And-Resource-Limits §7.1 |
| 目标内存分配率 | ≤ 80% | Deployment-And-Resource-Limits §7.1 |
| 全网关 P99 | < 500ms | Cloud-API-P99-Latency-SLA §3.1 |
| 各端点 P99 | 认证 300ms / 详情 100/350ms / 购买 800ms / 同步 500ms / 搜索 450ms | Cloud-API-P99-Latency-SLA §3.1 |
| 全局限流 / 每用户限流 | 10,000 req/min / 100 req/min（登录 20） | Cloud-Backend-Microservices §2.1 |
| 错误率告警 / P99 告警 | > 5% / P99 > 1s | Cloud-Backend-Microservices §4.2 |

---

## 2. 测试环境与准备

### 2.1 staging 测试环境

压测仅在 **staging** 执行（Deployment-And-Resource-Limits §2.1），与 dev/prod 物理隔离，防止压测流量污染生产：

| 配置项 | staging 值 | 说明 |
|--------|-----------|------|
| 集群规模 | 单集群，6 节点（8vCPU/16Gi） | 与生产 `app` 节点池同规格 |
| 业务副本 | 与服务 HPA min 一致（Analytics/Notification=1，其余=2） | HPA 开启，min=2 保底 |
| HPA 上限 | 与 Deployment §4.1 完全一致（Pose 2→8、Market 2→6、GW 2→6 等） | 验证扩容至上限路径 |
| 数据 | 脱敏生产副本 + 模拟数据 | 基数与生产同量级 |
| 网络 | 压测机与集群同区域（私有网），排除公网 RTT | 度量服务端口径 P99 |
| 探针/超时 | 与生产一致（含 2s/5s/3s 服务间超时、熔断阈值） | 保证结果可迁移 |

### 2.2 基线数据量

| 数据对象 | 基线量 | 用途 |
|----------|--------|------|
| 姿势库 | 50,000 条（published） | 列表/详情/搜索 |
| 市场姿势 | 20,000 条（published） | 市场首页/购买 |
| 用户 | 100,000 个（含 3,000 创作者） | 登录/鉴权/购买 |
| 训练记录 | 2,000 万条（近 90 天） | 同步/分析 |
| 缓存预热 | 热门姿势详情 + 市场价格预热至目标命中率 | 详情 P99 分命中/未命中两态度量 |

### 2.3 压测工具选型与部署

| 项 | 决策 |
|----|------|
| **首选工具** | **k6**（云原生、脚本即代码、分布式执行、内置阈值与场景编排） |
| **备选** | Gatling / JMeter（k6 不可用时回退，负载模型须等值转换） |
| 部署形态 | k6 Operator 部署于独立压测命名空间 `smartpose-loadtest`，Master 编排 + Worker 分布式加压 |
| 压测机 | 与 staging 集群同 VPC，8 节点（4vCPU/8Gi），目标单机 ≥ 4,000 req/s |
| 版本管理 | 压测脚本与数据入 Git 仓库 `qa/loadtest/`，随代码评审 |
| 隔离 | 压测流量经独立入口（staging Ingress 副本 + 独立域名 `api-staging.smartpose.com`） |

> **约束**：压测不得绕过网关直连微服务（除 4.5 容量测试的单服务定向加压，后者经内部路由并在网关留白）；所有压测流量必须经过与生产一致的限流、熔断、超时链路。

### 2.4 指标采集

Prometheus + Grafana 承担压测期**基线记录与瓶颈定位**职能（Prometheus-Grafana-Metrics §9.1）：

| 监控项 | 指标 | 压测期判定 |
|--------|------|-----------|
| 吞吐 | `sum(rate(http_server_requests_seconds_count[1m]))` | 对照网关 ~800 req/s/副本、Pose ~2,000 req/s/副本 |
| 延迟退化 | P50/P95/P99 直方图 | P99 峰值需 < 500ms（目标 2 倍即触发告警） |
| 错误率 | 5xx 占比 | 压测期 > 5% 视为容量瓶颈（Cloud-Backend §4.2） |
| 资源水位 | CPU / 内存 / 线程池队列 | CPU 分配率 > 70%、队列 > 95% 即扩展拐点 |
| 依赖瓶颈 | HikariCP pending / Kafka lag / ES 队列 | 识别中间件侧压力 |

```yaml
# Prometheus recording rule：压测基线回填（每次压测后由流水线更新）
groups:
  - name: smartpose.loadtest.baseline
    rules:
      - record: smartpose:service_capacity_max
        expr: |
          max by (service) (
            sum by (service) (rate(http_server_requests_seconds_count[1m]))
          )
      - record: smartpose:service_p99_baseline
        expr: |
          histogram_quantile(0.99,
            sum by (service, le) (rate(http_server_requests_seconds_bucket[5m])))
```

---

## 3. 测试设计

### 3.1 场景与脚本

按端点族设计混合流量模型，权重按业务真实分布折算，目标 P99 引用 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) §3.1，网关限流引用 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) §2.1：

| 端点族 | 代表端点 | 权重 | 目标 P99 | 每用户限流 |
|--------|----------|------|----------|-----------|
| **认证·登录** | `POST /auth/login` | 5% | 300ms | 20 req/min |
| **认证·刷新** | `POST /auth/refresh` | 5% | 300ms | 20 req/min |
| **用户** | `GET /users/me` | 5% | 300ms | 100 req/min |
| **姿势库·列表** | `GET /poses`（分页+过滤） | 25% | 400ms | 200 req/min |
| **姿势库·详情** | `GET /poses/{id}` | 20% | 命中 100ms / 未命中 350ms | 200 req/min |
| **姿势库·搜索** | `GET /poses/search` | 10% | 450ms | 200 req/min |
| **市场·首页/详情** | `GET /market/poses` | 10% | 400ms | 100 req/min |
| **市场·购买** | `POST /market/poses/{id}/purchase` | 2% | 800ms（含支付网关） | 100 req/min |
| **同步·上传/下载** | `POST /sync/upload`、`GET /sync/download` | 10% | 500ms | 50 req/min |
| **同步·状态/冲突** | `GET /sync/status` | 5% | 400ms | 50 req/min |
| **通知** | `GET /notifications` | 3% | 400ms | 100 req/min |

> 权重合计 100%。压测期购买/提现使用支付网关沙箱（Stripe test mode），禁止真实交易；详情接口按 80%/20% 构造缓存命中/未命中两态，验证 P99 分桶口径（Cloud-API-P99 §3.2）。

### 3.2 压测数据生成

| 数据 | 生成方式 | 要点 |
|------|----------|------|
| JWT 令牌池 | 预登录生成，按 VU 缓存 | 避免登录流量虚高；令牌 TTL 1h，压测前批量刷新 |
| 姿势 ID | `qa/loadtest/data/pose_ids.json`（20,000 条） | 随机取样，避免热点集中 |
| 用户凭证 | 10,000 个测试用户（`lt.user{0..9999}@smartpose.test`） | 每用户限流 100 req/min，需足量用户池避免误触发 429 |
| 幂等键 | 每次购买/上传生成 UUID `X-Idempotency-Key` | 与 Timeout-Retry-CircuitBreaker §4.3 对齐 |
| 同步载荷 | 训练记录 payload（10 条/批，含 keypoint_snapshot） | 与 Edge-Cloud-Protocol-Specs §4.3 结构一致 |
| 预热 | 压测前跑 10 分钟低负载预热 | 缓存升温、线程池扩张、JVM JIT 完成后进入稳态 |

### 3.3 工具脚本示意（k6）

```javascript
// qa/loadtest/smartpose-load.js — 混合流量负载脚本（日常峰值基线）
import http from 'k6/http';
import { check, sleep } from 'k6';
import { SharedArray } from 'k6/data';

const poseIds = new SharedArray('poses', () => JSON.parse(open('./data/pose_ids.json')));

export const options = {
  scenarios: {
    ramp_to_peak: {
      executor: 'ramping-vus',
      startVUs: 0,
      stages: [
        { duration: '10m', target: 2000 },   // 0 → 2,000：预热 + 缓存升温
        { duration: '10m', target: 6000 },   // 阶梯上升
        { duration: '10m', target: 10000 },  // 峰值窗口（≈ 8,000 req/s 基线）
        { duration: '5m',  target: 0 },
      ],
      gracefulRampDown: '30s',
    },
  },
  thresholds: {
    http_req_failed: ['rate<0.01'],                // 错误率 < 1%（不含预期 4xx）
    http_req_duration: ['p(99)<0.5'],              // 全网关 P99 < 500ms
    'http_req_duration{name:login}': ['p(99)<0.3'],
  },
};

const ENDPOINTS = [
  { name: 'login',       method: 'POST', path: '/api/v1/auth/login',            weight: 5 },
  { name: 'poses',       method: 'GET',  path: '/api/v1/poses?page=1&limit=20', weight: 25 },
  { name: 'pose_detail', method: 'GET',  path: '/api/v1/poses/{id}',            weight: 20 },
  { name: 'search',      method: 'GET',  path: '/api/v1/poses/search?q=瑜伽',    weight: 10 },
  { name: 'sync_download', method: 'GET', path: '/api/v1/sync/download',        weight: 10 },
  { name: 'market',      method: 'GET',  path: '/api/v1/market/poses',          weight: 10 },
  { name: 'purchase',    method: 'POST', path: '/api/v1/market/poses/{id}/purchase', weight: 2 },
];

function weightedPick(list) {
  const total = list.reduce((s, e) => s + e.weight, 0);
  let r = Math.random() * total;
  for (const e of list) { r -= e.weight; if (r <= 0) return e; }
  return list[list.length - 1];
}

export default function () {
  const ep = weightedPick(ENDPOINTS);
  const id = poseIds[Math.floor(Math.random() * poseIds.length)];
  const params = { headers: { Authorization: `Bearer ${__ENV.JWT}` } };
  const res = http.request(ep.method, `${BASE_URL}${ep.path.replace('{id}', id)}`, null, params);
  check(res, { 'status < 400': (r) => r.status < 400 });
  sleep(0.2);   // 虚拟用户思考时间，用于控制目标 QPS
}
```

---

## 4. 测试场景设计

> 五类场景执行顺序：负载 → 压力 → 峰值/突增 → 稳定性 → 容量。每类场景独立运行、独立报告；HPA 扩容验证与容量规划校准见 Section 7。

### 4.1 负载测试（Load Test）

| 项 | 内容 |
|----|------|
| **目标** | 验证日常峰值 8,000 req/s 与新品季峰值 24,000 req/s 下，P99 与错误率全程达标，HPA 正常扩容 |
| **方式** | 阶梯加压 0 → 8,000 → 24,000 req/s（每 10 分钟一级，脚本见 Section 3.3）；峰值窗口保持 ≥ 30 分钟 |
| **指标** | 全网关 QPS、各端点 P50/P95/P99、错误率、CPU/内存分配率、HPA 副本数 |
| **通过条件** | ① 8,000 req/s 稳态下各端点 P99 ≤ §3.1 目标；② 全网关 P99 < 500ms；③ 错误率 < 1%（不含预期 4xx）；④ CPU 分配率 ≤ 70%、内存 ≤ 80%；⑤ HPA 扩容事件出现在指标超线后 ~180s 内 |

### 4.2 压力测试（Stress Test）

| 项 | 内容 |
|----|------|
| **目标** | 在 24,000 req/s 基础上继续加压 30%~50%，找到系统**拐点（knee point）**与降级边界 |
| **方式** | 24000 → 31,200（+30%）→ 36,000（+50%）req/s 两段加压，每段持续 10 分钟或至错误率 > 5% 即停 |
| **指标** | QPS 拐点、P99 非线性上升点、429/1001 限流计数、熔断器状态（`resilience4j_circuitbreaker_state`） |
| **通过条件** | ① 明确记录拐点 QPS 与对应资源水位；② 网关全局限流 10,000 req/min 保护按预期触发（429 / `1001`），不雪崩；③ 熔断/降级快速失败生效（Timeout-Retry-CircuitBreaker §5.3）；④ 降压后 5 分钟内指标回落正常、错误率归零 |

### 4.3 稳定性测试（Soak / Stability Test）

| 项 | 内容 |
|----|------|
| **目标** | 长时间持续负载，验证内存泄漏、连接泄漏、GC 恶化与慢态累积 |
| **方式** | 8,000 req/s（日常峰值）持续 **30 分钟（回归基线）/ 60 分钟（发布前完整版）**，全程采样 |
| **指标** | 堆内存曲线、GC 频率与 STW（`jvm_gc_pause_seconds`）、HikariCP 连接数、线程数、Redis 命中率 |
| **通过条件** | ① 内存曲线平稳，无 OOMKill / 无持续爬升趋势；② GC STW P99 < 200ms；③ 连接/线程数平稳不增长；④ P99 首尾段差 < 15%（无慢态累积） |

### 4.4 峰值/突增测试（Spike / Burst Test）

| 项 | 内容 |
|----|------|
| **目标** | 验证突发流量下的扩容及时性与限流/熔断兜底，模拟新品季突增与活动瞬时并发 |
| **方式** | 以 1,000 req/s 低负载稳态为基线，30s 内瞬时注入 **10× 基线（10,000 req/s）** 并保持 5 分钟，随后 60s 骤降回 1,000 req/s |
| **指标** | 扩容首事件时间、副本数曲线、限流触发率、P99 是否瞬时击穿、恢复时间 |
| **通过条件** | ① 扩容立即触发（HPA §4.1 OR 策略 + 0 稳定窗口），端到端（不触发 CA）≤ 4 min 副本就绪；② 不出现扩容-缩容乒乓（HPA §8.2）；③ 高峰 5 分钟 P99 击穿不超过窗口的 20%；④ 骤降后缩容 ≥ 300s 稳定窗口、单步 1 副本、无振荡 |

### 4.5 容量测试（Capacity Test）

| 项 | 内容 |
|----|------|
| **目标** | 标定每服务**每副本吞吐上限**，与 Deployment-And-Resource-Limits §7.2 单副本能力对照校准 |
| **方式** | 单服务定向加压（固定副本数、经内部路由），逐级加压至 P95 拐点或错误率 > 5% |
| **指标** | 每副本 QPS 上限、P95/P99、CPU 利用率、线程池队列水位 |

**每服务容量标定目标**（参照 Deployment §7.2 / HPA §3.3 单副本能力）：

| 服务 | 单副本目标能力 | 判定信号 | 标定值记录 |
|------|----------------|----------|-----------|
| **API Gateway** | ~800 req/s | P95 < 100ms 前提下的最大 QPS | `smartpose:service_capacity_max{service=gateway}` |
| **Auth / User** | ~100 req/s（轻量 IO） | CPU 利用率 60% 对应 QPS | 同上 |
| **Pose** | ~2,000 req/s | P95 < 100ms；容量不足时 HPA Max 8 触发限流保护 | 同上 |
| **Market** | ~1,500 req/s | 订单写入为写密集，辅以消费滞后信号 | 同上 |
| **Sync** | WebSocket 1,000 连接/副本上限 | 每副本平均 800 连接触发扩容（HPA §7.2） | 连接数为标定维度 |
| **Analytics** | ClickHouse 聚合能力 | CPU 密集，内存上限 2Gi | 以聚合 QPS 计 |
| **Notification** | 事件消费能力 | 消费滞后 > 5,000 触发扩容 | 以事件吞吐计 |

**通过条件**：① 各服务标定值回填记录规则，与 Deployment §7.1 容量规划模型（峰值 × 1.25 突发余量）校验一致；② 标定值偏差 > 20% 时触发容量评审（Deployment §7.3）。

---

## 5. 指标与通过标准

### 5.1 核心指标

| 类别 | 指标 | 采集来源 | 压测关注阈值 |
|------|------|----------|-------------|
| **吞吐** | 全网关 QPS / 每服务 QPS | `http_server_requests_seconds_count` | 8,000 / 24,000 req/s 目标 |
| **延迟** | P50 / P95 / P99 | `http_server_requests_seconds_bucket` 直方图（0.05~10s 分桶） | P99 按 §3.1 端点目标 |
| **错误** | 错误率（5xx 占比） | `http_server_requests_seconds_count{status=~"5.."}` | > 5% 即容量瓶颈（Cloud-Backend §4.2） |
| **饱和度** | IO 线程池队列 | `executor_queued_tasks{type="io"}` | > 150 (75%) WARN / > 190 (95%) CRITICAL |
| **饱和度** | HikariCP pending | `hikaricp_connections_pending` | > 20（连接池饱和信号） |
| **饱和度** | GC 停顿 | `jvm_gc_pause_seconds` | STW P99 < 200ms |
| **资源** | CPU 分配率 | `container_cpu_usage_seconds_total` | ≤ 70%（扩容预警线） |
| **资源** | 内存分配率 | `container_memory_working_set_bytes` | ≤ 80%（OOM 预警线） |
| **连接** | WebSocket 连接数 | `smartpose_ws_connections` | 800/副本 触发扩容 |
| **熔断** | 熔断器状态 / 被拒调用 | `resilience4j_circuitbreaker_state` / `_not_permitted_calls` | OPEN 即关注 |

### 5.2 通过标准表

> 通过标准适用于**负载 / 稳定性 / 峰值 / 容量**四类场景；**压力场景**以"找到拐点且降级不雪崩"为通过条件（4.2）。

| 标准 | 阈值 | 说明 |
|------|------|------|
| **全网关 P99** | < 500ms | 全网关聚合，滚动窗口（Cloud-API-P99 §3.1） |
| **各端点 P99** | ≤ §3.1 端点目标 | 认证 300ms、详情 100/350ms、购买 800ms、同步 500ms、搜索 450ms |
| **错误率** | < 1% | 不含预期 4xx；`1001`/`1002` 计入可用性但不计入延迟 SLO（Cloud-API-P99 §3.2） |
| **CPU 分配率** | ≤ 70% | 超过视为容量不足信号（Deployment §7.1） |
| **内存分配率** | ≤ 80% | 超过有 OOM 风险（Deployment §7.1） |
| **OOM / 崩溃重启** | 0 次 | 压测全程无 `OOMKilled` / CrashLoopBackOff |
| **HPA 扩容及时** | 指标超线 ~180s 内出现扩容事件，端到端 ≤ 4 min（不触发 CA） | HPA-AutoScaling-Policy §8.2 |
| **HPA 无超调** | 副本收敛在 `min+1 ~ max`，不越 max，缩容单步 1 副本 | HPA-AutoScaling-Policy §8.2 |
| **线程池拒绝** | 0（`CallerRuns` 仅异常路径） | 拒绝策略为饱和信号（Thread-Pool-And-Async-Constraint §3.1） |
| **缓存命中率** | 详情 ≥ 90%、市场价格 ≥ 95% | 未命中率过高即 P99 长尾主因（Cloud-API-P99 §4.2） |

---

## 6. 瓶颈分析与调优

### 6.1 常见瓶颈与排查

| 瓶颈 | 压测信号 | 排查手段 | 处置 |
|------|----------|----------|------|
| **DB 慢查询** | 详情未命中 P99 > 350ms、`hikaricp_connections_pending` > 20 | `pg_stat_statements` + `log_min_duration_statement=200ms`（Cloud-API-P99 §4.2） | 索引、N+1 治理、Keyset 分页 |
| **Redis 命中率低** | 详情 P99 长尾、缓存命中 < 90% | Redis INFO / 命中率监控（Cloud-API-P99 §4.2） | TTL 校准、防击穿单飞 |
| **ES 查询慢** | 搜索 P99 > 450ms、`es-cb` OPEN | ES 慢查询日志、`search_after` 游标 | 索引、DSL 优化、降级 PG 模糊查询 |
| **线程池饱和** | `executor_queued_tasks{type="io"}` > 150、拒绝策略触发 | Thread-Pool-And-Async-Constraint §6.2 | 调参 / 扩副本 / 异步化摘除非关键路径 |
| **网关限流** | 429 / `1001`、错误率上升 | 限流计数指标（每用户 100 / 全局限流 10,000 req/min） | 扩容网关副本、评审限额 |
| **GC 停顿** | STW > 200ms、P99 尾部抖动 | `jvm_gc_pause_seconds`、堆内存曲线 | JVM 堆调整（Memory-And-GC-Tuning §3.1） |
| **连接池耗尽** | `connectionTimeout` / `SQLTransientConnectionException` | HikariCP metrics（20/服务） | 池大小 / 扩副本 |
| **服务间慢依赖** | 跨服务调用拖长 P99、熔断频繁 OPEN | Jaeger 链路（压测期采样调至 50%） | 超时/重试/熔断校准（Timeout-Retry-CircuitBreaker §5） |

### 6.2 调优闭环

```
压测执行 ─▶ 指标与链路分析 ─▶ 定位瓶颈（DB/Redis/ES/线程池/网关/GC）
    ▲                                    │
    │                                    ▼
    │                              变更落地
    │                          （代码/索引/配置/资源）
    │                                    │
    │                                    ▼
    └── staging 回归压测 ◀── 回填基线 ◀── 修复验证（同场景重跑）
              │
              ▼
       发布门禁（Section 8.4）
```

> **原则**：单次变更只调一项，回归同场景对比；修复后若 P99 劣化或容量不增，回退并复盘假设。避免"扩容掩盖性能缺陷"——先排查慢查询与依赖再扩容（Cloud-API-P99 §6.2）。

---

## 7. 与 HPA/容量联动

### 7.1 压测触发扩容验证

参照 [HPA-AutoScaling-Policy](../04-OPER/HPA-AutoScaling-Policy.md) §8 在负载/峰值场景中验证 HPA：

| 验证场景 | 输入 | 预期 |
|----------|------|------|
| **阶梯爬升** | QPS 以 5 分钟为阶梯线性上升 0 → 12,000 | CPU 过 60% 后 ~180s 内开始扩容，P99 全程 < 500ms |
| **突发尖峰** | 30s 内瞬时注入 3× 峰值 | 扩容立即触发（OR 策略 + 0 稳定窗口），限流保护兜底 |
| **长尾回落** | 高负载 30 分钟后骤降 | 缩容不早于 300s，单步 1 副本，无振荡 |
| **双指标压力** | 构造 CPU 低 / QPS 高的场景 | QPS 指标独立触发扩容（不依赖 CPU） |
| **连接数压力** | 逐批建立 WebSocket 至 1,500+ | 每副本平均 800 时触发扩容，缩容 600s 稳定窗口 |
| **指标故障注入** | 停止 prometheus-adapter 30s | HPA 保持副本数，CPU fallback 生效，告警上报 |

**验收**：扩容响应 ≤ 180s、无超调、稳定负载 1h 内扩缩事件 ≤ 4、压测全程 P99 < 500ms 且错误率 < 1%（HPA §8.2）。

### 7.2 容量规划校准

| 校准项 | 动作 |
|--------|------|
| **单副本能力** | 压测标定值 vs Deployment §7.2（网关 ~800、Pose ~2,000 req/s）比对，偏差 > 20% 触发评审 |
| **节点分配率** | 压测峰值下节点池 CPU 分配率 vs 70% 目标线，校验预留 30% CA 扩容空间是否充足 |
| **容量演进** | 峰值分配率 > 70% 持续 15 分钟 → 评估节点池扩容（24h 内）；HPA 达 Max 且错误率上升 → 紧急扩容（Deployment §7.3） |
| **限流保护** | 24,000 req/s 下需 ~12 副本而 HPA Max 8 → 确认网关全局限流保护兜底后系统仍可用 |

### 7.3 回归基线管理

| 项 | 规则 |
|----|------|
| **基线入库** | 每次压测产出的容量基线与 P99 基线回填 `smartpose:service_capacity_max`、`smartpose:service_p99_baseline` 记录规则 |
| **触发条件** | 每次发布（含 DB 结构、索引、缓存策略、依赖调用变更）运行延迟回归 |
| **判定** | P99 劣化 > 15% 告警、> 30% 不通过（Cloud-API-P99 §7.2，与 Edge-Inference-Latency-Targets §6.2 同口径） |
| **对照面板** | Grafana 容量看板 / SLO 面板实时对照基线与压测曲线（Prometheus-Grafana-Metrics §6.1） |

---

## 8. 执行与报告

### 8.1 执行流程

```
准备环境 ─▶ 数据生成与预热 ─▶ 前置检查 ─▶ 执行压测 ─▶ 数据采集 ─▶ 分析报告
   │              │              │            │            │            │
 确认 staging   2.2 数据量     网关/熔断/   4.x 场景     Prometheus   8.2 模板
 副本/HPA      + 令牌池        HPA 配置    按序执行      + Jaeger     缺陷分类
```
前置检查清单：staging 数据版本与生产一致、HPA/限流/熔断开关开启、告警静默（压测窗口内静默 `OrdersDrop` 等业务告警，Prometheus-Grafana-Metrics §7.2）、支付沙箱就绪。

### 8.2 结果报告模板

| 报告章节 | 内容 |
|----------|------|
| **环境与版本** | staging 集群、镜像 Tag、HPA/限流配置、数据快照版本 |
| **场景汇总** | 各场景：目标/实际 QPS、P50/P95/P99、错误率、通过/不通过 |
| **指标曲线** | QPS、P99、错误率、CPU/内存分配率、HPA 副本数 vs 预期曲线 |
| **HPA 时间线** | 扩容/缩容事件、触发指标值、响应耗时（对照 HPA §8.3 要求） |
| **瓶颈分析** | 定位结论、证据（慢 SQL / 命中率 / 队列水位 / 熔断状态） |
| **缺陷清单** | 缺陷 ID、严重级、复现场景、修复建议、负责人 |
| **基线更新** | 新容量基线 / P99 基线是否回填记录规则 |

### 8.3 缺陷分类

| 级别 | 定义 | 处理时限 |
|------|------|----------|
| **P0** | P99 超标 > 目标 2 倍、错误率 > 5%、雪崩/OOM | 立即修复，发布门禁阻断 |
| **P1** | 单端点 P99 超标、HPA 扩容不及时、限流误伤正常用户 | 发布前必须修复 |
| **P2** | 基线劣化 15%~30%、缓存命中率低于目标 | 本迭代内修复 |
| **P3** | 指标口径/报告缺陷、轻微资源浪费 | 排期优化 |

### 8.4 发布门禁

| 门禁规则 | 判定 | 动作 |
|----------|------|------|
| **P99 达标** | 任一端点 P99 > §3.1 目标 | **不通过，拦截发布** |
| **错误率** | > 1%（不含预期 4xx） | 拦截发布 |
| **资源水位** | CPU 分配率 > 70% 或内存 > 80%（负载场景） | 拦截发布，先扩容/调优 |
| **HPA 扩容** | 指标超线 180s 内未扩容、或发生乒乓 | 拦截发布 |
| **OOM / 崩溃** | 压测期间出现任意 OOMKill | 拦截发布 |
| **回归劣化** | P99 劣化 > 30%（相对基线） | 拦截发布 |

> **门禁优先级**：P99 不达标即拦截（Cloud-API-P99 §5.4 发布门禁同口径）；压测报告与基线回填是 release 流水线的强制产物，未通过不得进入生产发布。

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建，定义负载/压力/稳定性/峰值/容量五类场景、指标通过标准、瓶颈调优闭环与发布门禁 | Quality Team |

---

*本文档是 SmartPose 云端后端负载与压力测试套件的权威规范，容量基线与副本边界请参考 [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) Section 4.1（配置总表）和 Section 7（容量规划），P99 验收口径请参考 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1（各API延迟目标）和 Section 7（压测验证），HPA 扩容验证请参考 [HPA-AutoScaling-Policy](../04-OPER/HPA-AutoScaling-Policy.md) Section 8（压测验证），网关限流请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.1（网关限流）和 Section 4.2（指标采集与告警阈值），压测期监控与基线联动请参考 [Prometheus-Grafana-Metrics](../04-OPER/Prometheus-Grafana-Metrics.md) Section 9（压测联动）和 Section 8（SLO/错误预算），线程池饱和度信号请参考 [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) Section 6（可观测性），超时重试熔断请参考 [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) Section 5（熔断）和 Section 8（熔断与 SLO 联动），端点与错误码请参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 4（资源 API 端点）和 Section 2.4（错误码体系）。*
