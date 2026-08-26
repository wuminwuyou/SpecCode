# SmartPose - 运维与部署：结构化日志格式

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 4.1 (日志规范), Section 4.3 (分布式追踪)
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 2.2 (HTTP 标准头), Section 2.3 (通用响应格式)
- [Java-Spring-Backend-Style](../03-ENGR/Java-Spring-Backend-Style.md) — Section 4 (控制器层规范), Section 8 (异常处理规范)
- [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) — Section 3.5 (可观测性选型)
- [Prometheus-Grafana-Metrics](./Prometheus-Grafana-Metrics.md) — Section 3 (指标采集), Section 5 (告警配置)
- [Data-Encryption-And-Masking](../05-QUAL/Data-Encryption-And-Masking.md) — Section 4 (数据脱敏)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端 8 个微服务（API Gateway / Auth / User / Pose / Market / Sync / Analytics / Notification）的统一结构化日志格式，确保：

- 所有服务输出机器可读、字段一致的 JSON 单行日志，避免文本日志与跨行堆栈污染检索
- 日志可通过 `request_id`、`trace_id` 关联单次请求的完整生命周期
- 日志与 Jaeger 分布式追踪双向可查，缩短故障定位时间
- 敏感信息在日志输出前即被过滤与脱敏，杜绝 PII 落盘

### 1.2 结构化日志核心原则

| 原则 | 说明 | 落地手段 |
|------|------|----------|
| **机器可读** | 每条日志为合法 JSON，单行输出，杜绝文本拼接 | Logback + logstash-logback-encoder |
| **可关联** | 全链路携带 `request_id` / `trace_id` / `span_id` | MDC + W3C Trace Context |
| **可检索** | 字段固定、枚举可控，可直接作为 Loki/ELK 过滤字段 | 统一字段字典（见 Section 3） |
| **可脱敏** | 敏感字段在编码前即被剔除或掩码 | 字段级过滤 + 正则脱敏（见 Section 6） |

**日志输出链路**：

```
[8 个 Spring Boot 服务]  --(JSON 单行日志)-->  [Logstash / Promtail]
                                                    │
                              ┌─────────────────────┴─────────────────────┐
                              ▼                                           ▼
                         [Loki]  (保留 14 天)                      [Jaeger] (采样 10%)
                              │                                           │
                              ▼                                           ▼
                       [Grafana 检索/告警]                         [分布式追踪链路查询]
```

---

## 2. 日志级别规范

### 2.1 级别定义

日志级别遵循 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 4.1（日志规范）：

| 级别 | 含义 | 应包含的内容 | 输出目标 |
|------|------|--------------|----------|
| **ERROR** | 系统错误、未捕获异常 | 异常堆栈 `error_stack`、`error_type`、失败请求上下文 | ELK + 告警 |
| **WARN** | 业务警告（重试、降级、熔断） | 可恢复问题的上下文、重试次数 | ELK |
| **INFO** | 关键业务事件 | 登录、下单、支付回调、发布、同步完成等里程碑 | ELK + 控制台 |
| **DEBUG** | 详细调试信息 | 参数明细、SQL、中间值 | 控制台（仅开发） |
| **TRACE** | 帧级追踪信息 | 极少使用，仅指定疑难问题排查时临时开启 | 控制台（仅开发） |

### 2.2 各级别使用约定

| 级别 | 典型场景示例 |
|------|--------------|
| **ERROR** | 数据库连接失败、支付网关签名校验失败、Kafka 消费异常、未捕获异常 |
| **WARN** | 第三方接口超时进入重试、服务降级生效、限流触发、缓存击穿回源 |
| **INFO** | 用户注册/登录、订单创建/支付完成/退款、姿势发布/下架、离线包生成完成 |
| **DEBUG** | 请求参数、SQL 参数、内存缓存命中与否 |

### 2.3 环境级别策略

| 环境 | 根级别 | 生效级别 | 说明 |
|------|--------|----------|------|
| **dev** | DEBUG | `debug` | 控制台输出，仅日志关键字为 DEBUG 时可见 |
| **staging** | INFO | `info` | 与生产一致，便于预发布验收 |
| **prod** | INFO | `info`（业务包）/ `warn`（框架包） | 业务代码 INFO，第三方框架根级别降为 WARN，减少噪声 |

**不要输出的内容**（任何级别均禁止）：

- 密码、验证码、JWT 原始值、Refresh Token、支付令牌、银行卡号
- 用户坐标（GPS）、摄像头原始图像/关键点帧数据
- 完整的邮箱、手机号明文（必须脱敏，见 Section 6）
- SQL 完整拼接语句中绑定的敏感参数

---

## 3. 日志格式规范

### 3.1 格式总则

- 每条日志为**单行合法 JSON**，禁止多行文本日志、禁止 `log4j` 式拼接字符串
- 字段名使用 `snake_case`（与协议响应 `request_id` 等命名一致）
- 时间戳统一为 ISO8601（含时区偏移，如 `2026-08-21T09:30:00.123+08:00`）
- 编码器负责填充框架字段，业务代码只需调用 `log.info("...")` 并补充结构化字段

### 3.2 字段字典

| 字段 | 类型 | 必填 | 敏感 | 说明 |
|------|------|------|------|------|
| `timestamp` | string | ✅ | 否 | ISO8601 时间戳，含毫秒与时区 |
| `level` | string | ✅ | 否 | `ERROR` / `WARN` / `INFO` / `DEBUG` |
| `logger` | string | ✅ | 否 | 产生日志的类名 |
| `service` | string | ✅ | 否 | 服务名（如 `pose-service`） |
| `instance` | string | ✅ | 否 | Pod 实例标识（如 `pose-service-6b7f9c8d4-abcde`） |
| `trace_id` | string | ✅ | 否 | 全局追踪 ID，Jaeger W3C Trace Context `traceparent` 高 32 位 hex |
| `span_id` | string | ✅ | 否 | 当前调用跨度 ID，对应 Jaeger `span-id` |
| `request_id` | string | ✅ | 否 | 网关生成的应用层请求 ID，回传给客户端（见协议 Section 2.3） |
| `user_id` | string | 可选 | 否 | 已认证用户的 UUID |
| `device_id` | string | 可选 | **是** | 设备标识（取自 `X-Device-ID` 头） |
| `method` | string | 可选 | 否 | HTTP 方法（`GET` / `POST` 等） |
| `path` | string | 可选 | 否 | 请求路径（不含查询参数中的敏感值） |
| `status_code` | integer | 可选 | 否 | HTTP 状态码 |
| `latency_ms` | integer | 可选 | 否 | 服务端处理耗时（毫秒） |
| `message` | string | ✅ | 否 | 人类可读的日志消息，仅可包含脱敏后的参数 |
| `error_type` | string | 可选 | 否 | 异常类型/错误码（如 `RESOURCE_NOT_FOUND`） |
| `error_stack` | string | 可选 | 否 | 异常堆栈（仅 ERROR 输出，单行压缩） |
| `business` | object | 可选 | 否 | 业务自定义结构化字段（如 `order_id`、`pose_id`、`match_score`） |

**字段层级示意**：

```
{
  "timestamp": "...", "level": "...", "logger": "...",     // 框架字段
  "service": "...", "instance": "...",                      // 部署字段
  "trace_id": "...", "span_id": "...", "request_id": "...", // 关联字段
  "user_id": "...", "device_id": "...",                     // 身份字段
  "method": "...", "path": "...", "status_code": 200, "latency_ms": 45,
  "message": "...",                                          // 业务消息
  "error_type": "...", "error_stack": "...",                 // 错误字段
  "business": { "pose_id": "pose_001", "match_score": 87 }   // 自定义字段
}
```

### 3.3 示例日志

**INFO 请求完成日志**：

```json
{
  "timestamp": "2026-08-21T09:30:00.123+08:00",
  "level": "INFO",
  "logger": "com.smartpose.pose.controller.PoseController",
  "service": "pose-service",
  "instance": "pose-service-6b7f9c8d4-abcde",
  "trace_id": "463ac35c9f6413ad48485a3953bb6124",
  "span_id": "a1b2c3d4e5f60718",
  "request_id": "req_abc123",
  "user_id": "user_001",
  "device_id": "device_abc123",
  "method": "GET",
  "path": "/api/v1/poses/pose_001",
  "status_code": 200,
  "latency_ms": 45,
  "message": "获取姿势详情成功",
  "business": { "pose_id": "pose_001", "is_offline": true }
}
```

**ERROR 日志**：

```json
{
  "timestamp": "2026-08-21T09:30:05.678+08:00",
  "level": "ERROR",
  "logger": "com.smartpose.market.service.OrderServiceImpl",
  "service": "market-service",
  "instance": "market-service-8c2f1d9a-xyz12",
  "trace_id": "463ac35c9f6413ad48485a3953bb6124",
  "span_id": "b2c3d4e5f6071829",
  "request_id": "req_abc456",
  "user_id": "user_042",
  "method": "POST",
  "path": "/api/v1/market/poses/pose_009/purchase",
  "status_code": 502,
  "latency_ms": 1820,
  "message": "支付网关回调验证签名失败",
  "error_type": "PAYMENT_GATEWAY_ERROR",
  "error_stack": "com.smartpose.market.exception.BusinessException: ...\n\tat ...",
  "business": { "order_id": "ord_20260821_009" }
}
```

---

## 4. 请求上下文（MDC 设计）

### 4.1 网关入口生成上下文

请求进入 API Gateway 时生成并注入统一的关联标识：

```
[客户端请求]
    │  Header: X-Request-ID (可选，为空则网关生成)
    ▼
[API Gateway]
    ├── 生成 request_id = req_{uuid}
    ├── 生成 trace_id / span_id (W3C traceparent，见 Section 5)
    └── 注入 MDC: request_id / trace_id / span_id / user_id / device_id
    ▼
[下游微服务]  --- 通过响应/透传 Header 继承上下文 --->  [Logback 输出 JSON]
```

### 4.2 MDC 填充示例

**网关过滤器**：

```java
import org.slf4j.MDC;
import org.springframework.cloud.gateway.filter.GatewayFilterChain;
import org.springframework.cloud.gateway.filter.GlobalFilter;
import org.springframework.http.server.reactive.ServerHttpRequest;
import org.springframework.stereotype.Component;
import org.springframework.web.server.ServerWebExchange;
import reactor.core.publisher.Mono;
import java.util.UUID;

@Component
public class LoggingCorrelationFilter implements GlobalFilter {

    @Override
    public Mono<Void> filter(ServerWebExchange exchange, GatewayFilterChain chain) {
        String requestId = exchange.getRequest().getHeaders()
                .getFirst("X-Request-ID");
        if (requestId == null || requestId.isBlank()) {
            requestId = "req_" + UUID.randomUUID();
        }
        MDC.put("request_id", requestId);
        MDC.put("trace_id", extractTraceId(exchange));   // 来自 traceparent 头
        MDC.put("span_id", generateSpanId());
        // user_id / device_id 在 JWT 校验后注入
        return chain.filter(exchange)
                .doFinally(signalType -> MDC.clear());
    }
}
```

> 注意：Spring Cloud Gateway 基于 WebFlux，跨线程需在 `reactor.context` 与 MDC 之间手动桥接；上述 `MDC.put` 需配合 `onSubscription` / `doFinally` 保证线程上下文的注入与清理。

**下游微服务**（普通 Servlet 环境）：建议实现 `OncePerRequestFilter` 或使用 `HandlerInterceptor`，从请求头读取 `X-Request-ID`、`traceparent` 并 `MDC.put`，请求结束在 `finally` 中 `MDC.clear()`，防止线程池复用导致上下文串扰。

### 4.3 跨服务传递

| 传递方式 | 标识 | 说明 |
|----------|------|------|
| **HTTP Header** | `X-Request-ID` | 网关 → 各微服务，贯穿同步调用 |
| **W3C Trace Context** | `traceparent` / `tracestate` | 网关 → 各微服务，Jaeger 采集 |
| **消息头** | Kafka `message.headers` | 异步事件（`order.completed` 等）透传 `request_id` / `trace_id` |

### 4.4 WebSocket / 异步线程上下文传递

| 场景 | 处理要求 |
|------|----------|
| **WebSocket 会话** | 连接建立时以 `session_id` 为 MDC 键；心跳与消息处理线程内显式注入 `request_id` |
| **`@Async` / 线程池** | 使用 `TaskDecorator` 复制父线程 MDC，任务完成后清理 |
| **Kafka 消费者** | 消费前从消息头恢复 `request_id` / `trace_id` 至 MDC，处理完成清理 |
| **`CompletableFuture`** | 在每段异步阶段起点显式 `MDC.put`（React 线程无法自动继承） |

---

## 5. 关联追踪

### 5.1 与 Jaeger 的字段对应

日志 `trace_id` / `span_id` 与 Jaeger 追踪数据直接对应，遵循 W3C Trace Context：

| 日志字段 | W3C traceparent 片段 | Jaeger 对应 |
|----------|----------------------|-------------|
| `trace_id` | 第 2 段（32 位 hex，trace 高 32 位 hex） | TraceID |
| `span_id` | 第 3 段（16 位 hex） | SpanID |

**traceparent 头格式**：`traceparent: 00-{trace-id}-{span-id}-{flags}`，例如 `00-463ac35c9f6413ad48485a3953bb6124-a1b2c3d4e5f60718-01`。

### 5.2 传播方式

- 采样决策由网关根 Span 决定（默认 10%，高负载可降至 1%），子服务通过 `tracestate` 继承
- 未采样的请求仍保留 `request_id` 用于日志关联；`trace_id` 在日志中照常输出但 Jaeger 无追踪数据

### 5.3 日志与追踪关联查询

| 查询方向 | 方法 |
|----------|------|
| **日志 → 追踪** | 在 Loki/ELK 中检索 `trace_id="463a..."`，将 `trace_id` 复制到 Jaeger Trace 搜索框，查看完整调用链 |
| **追踪 → 日志** | 在 Jaeger 中选中 Span，复制其 `trace_id` / `span_id`，回 Loki 用 `trace_id="..."` 或 `span_id="..."` 过滤日志 |
| **请求级关联** | 客户端回执中的 `request_id` 直接命中网关及所有下游日志，一条 `req_xxx` 串起整条请求 |

**典型排查流程**：

```
用户上报请求失败 (request_id=req_abc456)
    ↓
[Loki] 检索 request_id="req_abc456" 按时间排序
    ↓
[Jaeger] 以日志中 trace_id 定位调用链 → 定位慢 Span / 失败 Span
    ↓
[回到日志] 查看该 Span 的 error_stack 与业务上下文 → 定位根因
```

---

## 6. 敏感信息脱敏

### 6.1 设计原则

- **源头过滤**：业务代码一律不把敏感字段放入 `message` / `business`；日志框架在编码前二次拦截
- **编码器级拦截**：Logback 自定义 `JsonProvider` / `MessageJsonProvider`，输出前对 `message` 执行正则脱敏
- **禁止记录数据清单**（Section 6.4）之外的数据不得进入日志

### 6.2 正则脱敏规则表

| 数据类型 | 匹配模式（示意） | 脱敏输出 |
|----------|------------------|----------|
| **邮箱** | `[\w.+-]+@[\w-]+\.[\w.]+` | `u***@***.com`（保留首字符与域名后缀） |
| **手机号** | `(?<!\d)(1[3-9]\d{9})(?!\d)` | `138****5678` |
| **密码/验证码** | 关键字 `password` / `pwd` / `code` 后接值 | `***` |
| **JWT/令牌** | `Bearer\s+[\w.-]+` | `Bearer ***` |
| **银行卡号** | `(?<!\d)(\d{4})-?(\d{4})-?(\d{4})-?(\d{4})(?!\d)` | `**** **** **** 1234` |
| **坐标（GPS）** | `lat[\":=]?(-?\d{1,3}\.\d+)` / `lng[\":=]?(-?\d{1,3}\.\d+)` | 整字段替换为 `"***"` |

### 6.3 日志关键字黑名单

`MDC` 键与日志消息中出现以下关键字时，相关值一律脱敏或丢弃：

```
password, pwd, secret, token, access_token, refresh_token, authorization,
card_number, cvv, payment_token, lat, lng, latitude, longitude, gps,
email, phone, id_card, idcard, ssn
```

### 6.4 禁止记录的数据清单

| 数据类别 | 示例 | 处理 |
|----------|------|------|
| 摄像头原始数据 | 图像帧、视频流 | 一律禁止，端侧已保证不上传 |
| 关键点帧序列 | `keypoint_snapshot` 全量帧 | 仅记录统计值（`match_score`、偏差计数） |
| 密码/口令 | 注册、登录明文 | 禁止 |
| 支付敏感数据 | 支付令牌、银行卡、CVV | 禁止，仅记录 `payment_method` |
| 用户精确坐标 | GPS 定位 | 禁止记录明细 |
| 完整 PII | 邮箱/手机号明文 | 必须脱敏后记录 |

### 6.5 与 Data-Encryption-And-Masking 的关系

- [Data-Encryption-And-Masking](../05-QUAL/Data-Encryption-And-Masking.md) 定义存储与传输层的加密/脱敏标准；本文档是其**日志输出侧**的延伸——凡入库前已加密的字段，日志侧一律不输出密文或明文
- 两文档共同保证"存储加密、传输加密、日志脱敏"三道防线，本规范将作为该文档引用依赖

---

## 7. Logback 配置

### 7.1 logback-spring.xml 完整示例

```xml
<?xml version="1.0" encoding="UTF-8"?>
<configuration>

    <!-- 异步 Appender：queueSize=10000，不丢弃策略 -->
    <appender name="ASYNC_JSON" class="ch.qos.logback.classic.AsyncAppender">
        <queueSize>10000</queueSize>
        <discardingThreshold>0</discardingThreshold>
        <neverBlock>false</neverBlock>
        <maxFlushTime>3000</maxFlushTime>
        <appender-ref ref="JSON_FILE"/>
    </appender>

    <!-- JSON 输出到 stdout，由容器日志收集 (Promtail/Filebeat) -->
    <appender name="JSON_STDOUT" class="ch.qos.logback.core.ConsoleAppender">
        <encoder class="net.logstash.logback.encoder.LogstashEncoder">
            <customFields>{"service":"${SERVICE_NAME:-unknown}"}</customFields>
            <includeMdcKeyName>request_id</includeMdcKeyName>
            <includeMdcKeyName>trace_id</includeMdcKeyName>
            <includeMdcKeyName>span_id</includeMdcKeyName>
            <includeMdcKeyName>user_id</includeMdcKeyName>
            <includeMdcKeyName>device_id</includeMdcKeyName>
            <timeZone>UTC</timeZone>
            <!-- message 输出前执行正则脱敏 -->
            <provider class="com.smartpose.common.logging.MaskingJsonProvider"/>
        </encoder>
    </appender>

    <appender name="JSON_FILE" class="ch.qos.logback.core.rolling.RollingFileAppender">
        <file>${LOG_DIR:-/var/log/smartpose}/${SERVICE_NAME:-unknown}.log</file>
        <rollingPolicy class="ch.qos.logback.core.rolling.TimeBasedRollingPolicy">
            <fileNamePattern>${LOG_DIR:-/var/log/smartpose}/${SERVICE_NAME:-unknown}.%d{yyyy-MM-dd}.log</fileNamePattern>
            <maxHistory>7</maxHistory>
        </rollingPolicy>
        <encoder class="net.logstash.logback.encoder.LogstashEncoder">
            <includeMdcKeyName>request_id</includeMdcKeyName>
            <includeMdcKeyName>trace_id</includeMdcKeyName>
            <includeMdcKeyName>span_id</includeMdcKeyName>
        </encoder>
    </appender>

    <!-- 根级别：生产环境 INFO，第三方包 WARN -->
    <root level="INFO">
        <appender-ref ref="ASYNC_JSON"/>
    </root>
    <logger name="org.springframework" level="WARN"/>
    <logger name="org.apache.kafka" level="WARN"/>
    <logger name="com.zaxxer.hikari" level="WARN"/>
</configuration>
```

### 7.2 多环境 profile 配置

| 环境 | 配置方式 | 根级别 | 说明 |
|------|----------|--------|------|
| **dev** | `application-dev.yml` + `logback-spring.xml`（`springProfile`） | DEBUG | 控制台彩色文本日志（非 JSON），便于本地调试 |
| **staging** | `springProfile name="staging"` | INFO | 与生产相同的 JSON 输出 |
| **prod** | `springProfile name="prod"` | INFO | JSON 输出 + 异步 Appender |

使用 `<springProfile name="dev">` / `<springProfile name="prod">` 切换 JSON 与文本编码器，避免开发环境被 JSON 噪声淹没。

### 7.3 异步 Appender 策略

| 参数 | 取值 | 说明 |
|------|------|------|
| `queueSize` | 10000 | 环形阻塞队列容量 |
| `discardingThreshold` | 0 | **不丢弃策略**：队列满时阻塞而非丢弃 ERROR/INFO，保证错误日志不丢失 |
| `neverBlock` | false | 生产保持 `false`（阻塞等待），仅在极端性能场景考虑 `true` 但需接受丢失 |
| `maxFlushTime` | 3000ms | 应用停机时最多等待刷盘时间 |

---

## 8. 采样与容量

### 8.1 日志采样策略

| 日志类型 | 采样策略 | 说明 |
|----------|----------|------|
| **ERROR / WARN** | 不采样，100% 记录 | 错误信息是排障核心，任何情况下不得丢 |
| **INFO 关键业务事件** | 100% 记录 | 登录、下单、支付等里程碑事件全量保留 |
| **INFO 请求访问日志** | 默认 10% 采样（可配置） | 高频只读接口（如姿势列表）采样，减少存储压力 |
| **DEBUG / TRACE** | 仅开发环境 | 生产不开启 |

> 采样与 Jaeger 采样相互独立：Jaeger 采样 10% 决定链路数据留存；日志采样决定应用日志留存，两者可分别配置。

### 8.2 Loki 保留策略

| 配置项 | 取值 | 说明 |
|--------|------|------|
| 保留时长 | **14 天** | 按 `timestamp` 时间范围留存，超期自动删除 |
| 索引方式 | Label + 全文 | 以 `service`、`level`、`request_id`、`trace_id` 为 Label，正文全文检索 |
| 归档 | 14 天后可选导出冷存储 | 合规审计需求单独归档，不进入在线查询 |

### 8.3 日志量预估

| 服务 | 预估日日志量（GB） | 说明 |
|------|--------------------|------|
| API Gateway | ~18 | 全量访问日志是主要来源，采样后降至 ~5 |
| Pose Service | ~12 | 查询热点服务，采样后 ~4 |
| Market Service | ~6 | 支付回调等全量关键事件 |
| Sync Service | ~8 | 同步事件量较大 |
| Auth / User | ~4 | 登录、注册事件为主 |
| Analytics | ~3 | 批量任务日志 |
| Notification | ~2 | 推送事件 |
| **合计** | **~53（采样后 ~32）** | 保留 14 天 ≈ **450 GB** 磁盘预算 |

---

## 9. 日志治理与告警

### 9.1 日志错误率告警

| 告警项 | 规则 | 阈值 | 级别 |
|--------|------|------|------|
| 错误率突增 | 5 分钟窗口 `level="ERROR"` 计数 | 环比上升 > 100% | P1 |
| 错误率绝对值 | 每 5 分钟 ERROR 日志数 | > 500 条/5min | P2 |
| 异常无告警静默 | ERROR 持续 30 分钟 | 计数为 0（疑似链路断开） | P2 |

### 9.2 关键错误关键字告警

| 关键字 | 含义 | 触发动作 |
|--------|------|----------|
| `PAYMENT_GATEWAY_ERROR` | 支付网关异常 | P0 值班通知 + 自动重试检查 |
| `SIGNATURE_VERIFY_FAILED` | 回调签名校验失败 | P0 安全告警 |
| `CIRCUIT_BREAKER_OPEN` | 熔断开启 | P1 告警 |
| `KAFKA_CONSUMER_ABORT` | 消费者阻塞/终止 | P1 告警 |
| `DB_CONNECTION_POOL_EXHAUSTED` | 连接池耗尽 | P0 告警 |
| `OFFLINE_PACKAGE_GENERATE_FAILED` | 离线包生成失败 | P2 告警 |

### 9.3 检索约定

| 场景 | 建议查询 |
|------|----------|
| 单请求全链路 | `{service=~".+"} |= "req_abc456"` |
| 某服务错误趋势 | `{service="pose-service"} \| level="ERROR"` |
| 慢请求定位 | `{service="pose-service"} \| json \| latency_ms > 1000` |
| 关联追踪 | 以日志 `trace_id` 跳转 Jaeger |

### 9.4 日志平台管理

- **权限隔离**：Loki/Grafana 按团队与角色划分只读/只写权限；生产日志仅运维与后端负责人可查
- **变更审批**：新增字段字典项、修改采样率、调整保留期需经过架构评审
- **审计**：告警规则、脱敏规则变更留痕；被脱敏日志提供单独脱敏复核通道
- **容量监控**：接入 [Prometheus-Grafana-Metrics](./Prometheus-Grafana-Metrics.md) Section 3（指标采集），对 Loki 存储水位与日志量趋势设置 Grafana 面板告警

---

## 10. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 运维与部署批次的结构化日志格式核心规范，日志级别定义请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 4.1（日志规范）和 Section 4.3（分布式追踪），请求头与响应 `request_id` 约定请参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 2.2（HTTP 标准头）和 Section 2.3（通用响应格式），日志输出代码规范请参考 [Java-Spring-Backend-Style](../03-ENGR/Java-Spring-Backend-Style.md) Section 4（控制器层规范），技术选型请参考 [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) Section 3.5（可观测性选型），指标与监控面板请参考 [Prometheus-Grafana-Metrics](./Prometheus-Grafana-Metrics.md) Section 3（指标采集）和 Section 5（告警配置），敏感字段加密与存储脱敏请参考 [Data-Encryption-And-Masking](../05-QUAL/Data-Encryption-And-Masking.md) Section 4（数据脱敏）。*
