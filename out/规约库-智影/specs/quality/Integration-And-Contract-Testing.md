# SmartPose - 质量与安全：集成与契约测试

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 2 (通用协议规范), Section 4 (资源 API), Section 8 (API 变更管理)
- [Dependency-Inversion-and-Rules](../02-ARCH/Dependency-Inversion-and-Rules.md) — Section 5 (依赖注入规范), Section 6 (依赖注入与测试)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2 (微服务详细设计), Section 3 (服务间通信), Section 4 (可观测性)
- [Java-Spring-Backend-Style](../03-ENGR/Java-Spring-Backend-Style.md) — Section 9 (测试规范)
- [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) — Section 2.3 (环境差异矩阵)
- [Container-Image-Build-Standards](../04-OPER/Container-Image-Build-Standards.md) — Section 3 (镜像构建规范)
- [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) — Section 2 (日志格式规范)
- [OAuth2-JWT-Authentication-RBAC](./OAuth2-JWT-Authentication-RBAC.md) — Section 4.1 (JWT认证流程), Section 4.2 (API鉴权要求)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 的集成测试与契约测试规范，覆盖移动端（React Native）与云端 8 个微服务之间的协作正确性验证，回答三类核心问题：

| 问题 | 手段 | 运行频率 |
|------|------|----------|
| **微服务间协作是否正确**（REST 同步 / Kafka 事件的请求响应、超时、错误码） | Testcontainers 集成测试 + Kafka 断言 | 每次 MR |
| **API 契约是否稳定**（上下游对接口假设一致、可独立演进） | Pact 消费者驱动契约 + Pact Broker | 每次 MR |
| **端云契约是否一致**（响应格式 `code/message/data/timestamp/request_id`、camelCase、1xxx-7xxx 错误码） | 契约测试 + E2E（staging） | 每次发版 / 每日 |

### 1.2 角色分工

| 角色 | 负责的测试 | 产物 |
|------|-----------|------|
| 移动端工程师 | 消费者契约（App→网关）、端侧单元/组件测试 | Pact 契约、Jest 测试 |
| 后端服务工程师 | 提供者契约验证、服务集成测试 | 验证结果、Testcontainers 测试 |
| QA 工程师 | E2E 场景、staging 验收、缺陷跟踪 | E2E 用例、测试报告 |
| DevOps / SRE | CI 流水线、Pact Broker、门禁与回滚 | 流水线 YAML、门禁策略 |

---

## 2. 测试分层

### 2.1 四层测试模型

```
┌─ 端到端 E2E（staging/每日·通过率100%）：注册→购买→下载→训练→同步→分析
├─ 集成测试（Testcontainers）：服务间 REST + Kafka · 真实 PG/Redis/Kafka
├─ 契约测试（Pact CDC）：消费者→Broker→提供者验证 · 轻量可并行
├─ 单元测试（JUnit5/Mockito）：纯内存 · 后端≥80% 移动端≥75%
└──────────────────────────────────────────────────────────────────
```

### 2.2 各层职责与覆盖率目标

| 层 | 职责 | 运行环境 | 覆盖率目标 | 时长预算 |
|----|------|----------|------------|----------|
| 单元测试 | 单类逻辑、分支、异常路径 | 本地 / CI | 后端行覆盖 ≥ 80%，移动端 ≥ 75% | < 5 min |
| 契约测试 | 消费者对提供者的请求/响应及事件载荷假设 | CI + Pact Broker | 关键 API 契约 100%（§3.5） | < 10 min |
| 集成测试 | 服务 + 真实 PG/Redis/Kafka 的持久化、缓存、消息行为 | CI（Testcontainers） | 涉及外部依赖路径 ≥ 60% | < 15 min |
| 端到端测试 | 跨端云全链路业务、鉴权/计费/同步链路 | staging | 关键场景 100%（回归基线） | < 30 min |

---

## 3. 契约测试

### 3.1 消费者驱动契约（CDC）流程

SmartPose 采用 **Pact**。契约由**消费者**（移动端、API Gateway、上游微服务）定义，**提供者**（下游微服务）验证。

```
消费者 ─(1)编写测试 → (2)生成契约 JSON ──发布──▶ Pact Broker ──(4)拉取──▶ 提供者
                                                    ▲ (3)存版本+tag          │
消费者 ◀──(7)验证通过继续发布 ◀──结果──(6)回写验证 ◀────────────(5)运行验证(mock真实依赖)
(8) can-i-deploy 门禁（§7.2）
```

| 环节 | 责任方 | 约束 |
|------|--------|------|
| 契约定义 | 消费者 | 只描述**真实需要**的字段，使用匹配器（matcher）而非固定值 |
| 契约版本 | 消费者 | 契约版本 = 消费者应用版本 |
| 提供者验证 | 提供者 | 对**所有**消费者契约验证，任一失败即阻断发布 |
| 结果发布 | 提供者 | 结果写回 Broker，供 `can-i-deploy` 读取 |

### 3.2 契约示例

#### 3.2.1 移动端 → 云端（GET /api/v1/poses/{id}）

```json
{
  "consumer": { "name": "smartpose-mobile-app" },
  "provider": { "name": "pose-service" },
  "interactions": [
    {
      "description": "get a published pose by id",
      "request": {
        "method": "GET", "path": "/api/v1/poses/pose_001",
        "headers": {
          "Accept": "application/json",
          "Authorization": { "pact:matcher:type": "regex", "regex": "Bearer .+", "value": "Bearer eyJhbGciOiJSUzI1NiJ9" },
          "X-Device-ID": "device_abc123", "X-App-Version": "1.2.3", "X-Platform": "ios"
        }
      },
      "response": {
        "status": 200, "headers": { "Content-Type": "application/json" },
        "body": {
          "code": 200, "message": "success",
          "data": {
            "pose_id": "pose_001", "name": "下犬式", "type": "yoga", "is_offline": true,
            "version": { "pact:matcher:type": "regex", "regex": "\\d+\\.\\d+\\.\\d+", "value": "2.1.0" }
          },
          "timestamp": { "pact:matcher:type": "integer", "value": 1724256000000 },
          "request_id": "req_abc123"
        }
      }
    }
  ],
  "metadata": { "pactSpecification": { "version": "3.0.0" }, "smartpose-api": { "version": "1.2.3" } }
}
```

#### 3.2.2 微服务间（Market → Pose 内部解锁，同步 REST 超时 5s）

```json
{
  "consumer": { "name": "market-service" },
  "provider": { "name": "pose-service" },
  "interactions": [
    {
      "description": "unlock a purchased pose after payment",
      "request": {
        "method": "POST", "path": "/api/v1/internal/poses/pose_123/unlock",
        "headers": {
          "Content-Type": "application/json",
          "X-Internal-Token": { "pact:matcher:type": "regex", "regex": "itk_[a-z0-9]{16}", "value": "itk_a1b2c3d4e5f6a7b8" }
        },
        "body": { "order_id": "ord_20260821_001", "buyer_id": "user_123456" }
      },
      "response": {
        "status": 200, "headers": { "Content-Type": "application/json" },
        "body": {
          "code": 200, "message": "success",
          "data": { "pose_id": "pose_123", "unlocked": true },
          "timestamp": { "pact:matcher:type": "integer", "value": 1724256000000 },
          "request_id": "req_order_001"
        }
      }
    }
  ],
  "metadata": { "pactSpecification": { "version": "3.0.0" }, "smartpose-internal-api": { "version": "1.0.0" } }
}
```

#### 3.2.3 Kafka 消息契约（Pact Message：order.completed）

```json
{
  "consumer": { "name": "analytics-service" },
  "provider": { "name": "market-service" },
  "messages": [
    {
      "contents": {
        "event_type": "order.completed", "order_id": "ord_20260821_001",
        "pose_id": "pose_123", "buyer_id": "user_123456",
        "price": { "pact:matcher:type": "number", "value": 4.99 }, "currency": "USD",
        "occurred_at": { "pact:matcher:type": "integer", "value": 1724256005000 }
      },
      "metadata": { "topic": "smartpose.events.order", "key": "ord_20260821_001" }
    }
  ],
  "metadata": { "pactSpecification": { "version": "3.0.0" } }
}
```

### 3.3 契约版本与兼容性

| 契约变更类型 | 兼容性 | 动作 |
|--------------|--------|------|
| 响应新增字段 / 值域放宽 / 新增枚举 | ✅ 向后兼容 | 提供者验证匹配器可扩展，消费者可选消费 |
| 修改字段名 / 类型 / 删除字段 | ❌ 破坏性 | 进入废弃流程，`/api/v2/` 共存（Edge-Cloud-Protocol-Specs §8.1/8.2，废弃窗口 ≥ 3 个月） |
| 新增请求头 / 必填字段 / Kafka 消息字段变更 | ⚠️ 谨慎 | 消费者先发布契约/升级，再改提供者并做消息契约验证 |

### 3.4 契约生命周期管理

| 阶段 | 动作 | 工具/命令 |
|------|------|-----------|
| 编写消费者测试 → 发布契约 | 定义交互与匹配器，运行并发布 | Pact 测试框架（Jest/JUnit5）→ `pact-broker publish` |
| 标记版本 | 打分支/环境 tag | `pact-broker create-version-tag --tag main/staging` |
| 提供者验证 | 拉取匹配契约执行验证并回写结果 | Gradle/Maven Pact plugin（CI 自动） |

### 3.5 关键契约清单（覆盖率基线）

| 契约对 | 类型 | 覆盖要求 |
|--------|------|----------|
| App → Pose / Market / Sync（姿势、购买、同步读接口） | REST | 全部读接口 + 购买/同步链路（含 `6xxx`/`7xxx` 错误码） |
| API Gateway → Auth（JWT 验证） | REST | 2s 超时契约必须覆盖 |
| Market → Pose（支付后解锁） | REST | 5s 超时 + 内部令牌契约必须覆盖 |
| Sync → User（同步取用户信息） | REST | 3s 超时契约必须覆盖 |
| Kafka 事件契约（`user.registered`/`pose.published`/`order.completed`/`training.completed`） | Kafka | 全部消息契约必须覆盖（详见 §4.2） |

---

## 4. 集成测试

### 4.1 服务间集成（Testcontainers）

集成测试使用 **Testcontainers** 启动**真实**中间件容器（PostgreSQL/Redis/Kafka），禁止用 H2 等内存替身替代被测真实中间件；容器地址通过 `@DynamicPropertySource` 注入 `spring.datasource.url` / `spring.kafka.bootstrap-servers` / `spring.data.redis.host`，与生产差异见 Deployment-And-Resource-Limits §2.3。

```java
@Testcontainers
@SpringBootTest(webEnvironment = RANDOM_PORT)
class SyncServiceIntegrationTest {
    @Container static final PostgreSQLContainer<?> POSTGRES =
            new PostgreSQLContainer<>("postgres:16-alpine")
                    .withDatabaseName("smartpose_sync").withUsername("smartpose").withPassword("smartpose");
    @Container static final KafkaContainer KAFKA =
            new KafkaContainer(DockerImageName.parse("confluentinc/cp-kafka:7.5.0"));
    @Container static final GenericContainer<?> REDIS =
            new GenericContainer<>("redis:7-alpine").withExposedPorts(6379);

    @Test void uploadThenDownloadIncrementalRecords() {
        // POST /api/v1/sync/upload 上传增量记录 → POST /api/v1/sync/download 返回且无冲突（code=200）
    }
}
```

### 4.2 事件驱动集成测试（Kafka 消息断言）

```java
@Test void publishesOrderCompletedAfterPaymentSuccess() throws InterruptedException {
    CountDownLatch latch = new CountDownLatch(1);
    kafkaTemplate.send("smartpose.events.order", "ord_20260821_001", orderCompletedEvent());
    assertTrue(latch.await(5, TimeUnit.SECONDS), "order.completed 应在 5s 内被消费");
    // 断言载荷与契约一致；断言 Sync 解锁、Analytics 收到事件
}
```

| 事件 | 主题（约定） | key | 断言要点 |
|------|--------------|-----|----------|
| `user.registered` | `smartpose.events.user` | `user_id` | 含 `email`/`user_type`；Notification 触发欢迎邮件 |
| `pose.published` | `smartpose.events.pose` | `pose_id` | 含 `version`；Market 创建市场记录 |
| `order.completed` | `smartpose.events.order` | `order_id` | 含 `price`/`currency`；Sync 解锁、Analytics 聚合 |
| `training.completed` | `smartpose.events.training` | `record_id` | 含 `match_score`/`duration_seconds` |

> **超时对齐**：事件断言最长等待 5s，与 Cloud-Backend-Microservices §3.1 的 REST 超时（2s/5s/3s）同源，超出即失败，避免掩盖消费延迟。

### 4.3 外部依赖替身（支付网关 / 推送服务）

外部系统（Stripe/PayPal、APNs/FCM、短信/邮件）不得在测试中真实访问。替身策略：

| 外部依赖 | 替身类型 | 实现方式 | 验证内容 |
|----------|----------|----------|----------|
| Stripe/PayPal 支付网关 | **Stub + 契约** | WireMock 本地 HTTP Stub 返回固定回调 | 成功/失败/退款回调、签名校验、幂等键 |
| APNs/FCM 推送 | **Mock** | 推送接口 Mock（构造器注入） | 载荷、目标设备、重试次数 |
| 短信/邮件 | **Fake** | 内存收件箱，断言"应发送" | 模板、收件人、触发时机 |

```java
stubFor(post(urlEqualTo("/webhooks/payment")).withRequestBody(matchingJsonPath("$.id"))
        .willReturn(okJson("{\"received\": true}")));
new PaymentCallbackHandler(paymentGatewayClient,  // WireMock Stub
        notificationService,  // Mockito Mock
        poseService);         // 契约桩（解锁结果）
```

> **原则**：外部依赖一律以接口抽象注入（§6）；集成测试用 WireMock Stub、单元测试用 Mock、E2E 用网关沙箱，任何情况下测试不得产生真实支付/推送。

---

## 5. 端到端测试

### 5.1 全链路 E2E 场景

E2E 覆盖核心业务主线**用户从注册到获得训练分析**（注册→登录→购买→下载离线包→训练→同步→分析），在 staging 执行：

**E2E 用例清单**：

| # | 场景 | 关键断言 | 涉及服务 |
|---|------|----------|----------|
| E2E-01 | 新用户注册 → 欢迎通知 | 用户落库、`user.registered` 被消费 | Auth, Notification, Analytics |
| E2E-02 | 登录 → 刷新令牌 → 鉴权调用 | JWT 生命周期、`2xxx` 错误码 | Auth, API Gateway |
| E2E-03 | 购买（Fake 支付）→ 姿势解锁 | 订单 `completed`、`order.completed`、解锁生效 | Market, Pose, Sync |
| E2E-04 | 下载离线包 → checksum → 断点续传 | 包完整、manifest 一致、重试无重复 | Pose, Sync, 移动端 |
| E2E-05 | 训练完成 → 记录同步 | 增量上传、无冲突、`training.completed` | 移动端, Sync, Analytics |
| E2E-06 | 多设备同步冲突 → 解决 | 冲突检测、`7001`/`7002`、解决后一致 | 移动端, Sync |

### 5.2 E2E 环境与数据管理

| 管理项 | 规范 |
|--------|------|
| 执行环境 | 专用 staging 集群（Deployment-And-Resource-Limits §2.3），与 dev/prod 物理隔离 |
| 测试账户 | 命名 `e2e.{scenario}.{run_id}@smartpose.test`，跑完即清理 |
| 支付 | 网关沙箱（Stripe test mode）+ 测试卡号，禁止真实交易 |
| 数据清理 | 每次 E2E 前命名空间级重置（DB 快照恢复 / truncate + 种子数据） |
| 失败处理 | 保留现场（日志/截图/DB dump）；自动重试仅一次，重试仍失败即提缺陷；全链路注入 `X-Request-ID`（`e2e_{run_id}`）串联日志与追踪（Structured-Logging-Format §2） |

---

## 6. 依赖倒置与可测试性

### 6.1 接口抽象如何支撑测试

可测试性的根基是依赖倒置（Dependency-Inversion-and-Rules §2/§5）：服务层面向接口、依赖构造器注入。该约束让所有测试得以成立——契约测试以契约桩替换 DB/Redis/网关、集成测试以 WireMock Stub 替换外部服务、单元测试以 Mock/Stub/Spy/Fake 替换任意协作者（Java-Spring-Backend-Style §9）。

```
Mock/Stub/Fake ──构造器注入──▶ PoseService 接口（抽象） ◀──实现── PoseServiceImpl
   （单元测试替换实现）          getPoseById() listPoses()     └→ PoseRepository(接口)
                                                                     │ Testcontainers PG / InMemory
（集成/契约测试：以契约桩替换 DB/Redis/网关，只保留被测接口行为）
```

### 6.2 构造器注入与单元测试示例

后端必须使用构造器注入（Java-Spring-Backend-Style §4.2），禁止字段注入，保证测试可在无 Spring 上下文下构造被测对象。

```java
// ✅ 面向接口 + 构造器注入
@RequiredArgsConstructor @Service
class PurchaseServiceImpl implements PurchaseService {
    private final PaymentGatewayClient paymentGatewayClient; // 接口
    private final PoseService poseService;                    // 接口
    private final NotificationService notificationService;    // 接口
    private final OrderRepository orderRepository;
}

// ✅ 单元测试（Mockito）：mock 接口、注入实现、行为断言
@ExtendWith(MockitoExtension.class)
class PurchaseServiceImplTest {
    @Mock PaymentGatewayClient paymentGatewayClient;
    @Mock PoseService poseService;
    @Mock NotificationService notificationService;
    @Mock OrderRepository orderRepository;
    @InjectMocks PurchaseServiceImpl purchaseService;

    @Test void purchase_completesAndPublishesEvent_whenPaymentSucceeds() {
        when(paymentGatewayClient.charge(anyString(), anyString())).thenReturn(true);
        PurchaseResponse response = purchaseService.purchase(new PurchaseRequest("pose_123", "stripe_tok_abc", "user_456"));
        assertThat(response.paymentStatus()).isEqualTo("completed");
        verify(poseService).unlockPose("pose_123", "user_456");
        verify(notificationService).sendOrderConfirmation("user_456");
    }
}
```

| 替身类型 | 适用层 | 用途 | 反模式 |
|----------|--------|------|--------|
| Mock | 单元 | 验证调用行为（`verify`） | 在集成/E2E 中 mock 被测服务自身 |
| Stub | 单元/契约 | 固定返回值 | Stub 被测代码内部逻辑 |
| Fake | 集成 | 内存实现（InMemory 收件箱/DB） | 用 Fake 替代被测真实中间件（应 Testcontainers） |
| Spy | 单元 | 记录调用信息 | 对第三方库过度 spy |
| WireMock Stub | 集成 | 外部 HTTP 依赖（支付/推送回调） | 用 WireMock 替代被测服务 |

---

## 7. 契约治理与 CI

### 7.1 契约验证在 CI 流水线中的位置

SmartPose CI 采用 GitLab CI。契约验证作为独立 stage 位于"单元测试"与"集成测试"之间。

```yaml
# .gitlab-ci.yml（核心片段）
stages: [build, unit-test, contract-test, integration-test, e2e, deploy-gate]

variables:
  PACT_BROKER_URL: "https://pact.smartpose.internal"
  PACT_BROKER_TOKEN: "$PACT_BROKER_TOKEN_CI"

contract-test:                       # 契约测试：发布 / 验证
  stage: contract-test
  rules: [{ if: '$CI_COMMIT_BRANCH == "main"' }]   # 仅主干发布契约
  script:
    - ./mvnw pact:publish                            # 消费者发布契约
    - ./mvnw pact:verify                             # 提供者验证
    - pact-broker create-version-tag --pacticipant pose-service --version $CI_COMMIT_SHA --tag staging

can-i-deploy:                        # 发布门禁：校验依赖链
  stage: deploy-gate
  script:
    - pact-broker can-i-deploy --pacticipant pose-service --version $CI_COMMIT_SHA --to-environment staging
    - pact-broker can-i-deploy --pacticipant pose-service --version $CI_COMMIT_SHA --to-environment prod
```

| 分支 | 消费者发布 | 提供者验证 | E2E | 门禁 |
|------|-----------|-----------|-----|------|
| feature/* | ❌ | ✅ 对本分支契约验证 | ❌ | 单元 + 契约通过即可 |
| main | ✅ 发布 + `main` tag | ✅ 全部契约验证 | ✅ staging | `can-i-deploy` → staging |
| release/* | ✅ 发布 + `release` tag | ✅ 全部契约验证 | ✅ staging 完整回归 | `can-i-deploy` → prod |

### 7.2 Pact Broker 与 can-i-deploy 门禁

| 门禁 | 判定规则 | 不通过时 |
|------|----------|----------|
| 契约验证通过率 | 提供者对**全部**相关消费者契约验证 = 100% | 阻断发布，定位"我破坏了谁" |
| can-i-deploy → staging | 消费者契约已发布、已验证、无未验证待部署版本 | 阻断合并 main |
| can-i-deploy → prod | staging 验证通过 + 无与已部署版本冲突 | 阻断 release 流水线 |
| 契约删除 | 契约不可删除，只能标记 `superseded` | 审计 + 通知 |

> **依赖链治理**：`can-i-deploy` 沿依赖方向递归校验。如 Market Service 发布前，须校验其依赖的 Pose Service、其消费者 Sync/Analytics/Notification 的契约全部通过。

### 7.3 发布门禁规则

| 规则 | 阈值 | 责任人 |
|------|------|--------|
| 单元测试 / 集成测试通过率 | 100% | 各服务 Owner |
| 契约验证通过率（相关消费者） | 100% | 服务 Owner + 受影响消费者 Owner |
| E2E 通过率（回归基线） | 100% | QA |
| 覆盖率门槛 | 后端 ≥ 80%，移动端 ≥ 75% | 各服务 Owner |

### 7.4 失败处理与回滚

| 失败场景 | 处理动作 | 回滚策略 |
|----------|----------|----------|
| 提供者验证失败 | 阻断发布，查看失败交互，修复代码或与消费者协商契约 | 不发布；已发布则回滚 |
| `can-i-deploy` 失败 | 定位未验证的消费者契约，通知对应团队 | 不发布 |
| staging E2E 失败 | 保留现场 → 提缺陷 → 修复后重跑完整回归 | 不回滚 staging |
| prod 契约回归 | 触发回滚到上一**完整通过** `can-i-deploy` 的版本 | 自动回滚 + 通知消费者 |
| 消费者发布错误契约 | 回滚契约版本，通知消费者修复重发 | 回滚消费者发布 |

> **回滚一致性**：回滚目标必须是曾完整通过 `can-i-deploy` 的版本；回滚后重新执行 `can-i-deploy` 确认依赖链仍满足。

---

## 8. 质量指标与报告

### 8.1 质量指标

| 指标 | 定义 | 目标 | 数据来源 |
|------|------|------|----------|
| 契约验证通过率 | 通过的相关消费者契约数 / 总数 | 100%（发布前） | Pact Broker |
| E2E 通过率 | 通过的 E2E 用例 / 总用例 | 100%（回归基线） | E2E 报告 |
| 代码覆盖率 | 行/分支覆盖率 | 后端 ≥ 80%，移动端 ≥ 75% | JaCoCo / Jest |
| 单元 / 集成测试通过率 | 通过的用例 / 总用例 | 100% | CI 报告 |
| 缺陷漏出率 | prod 缺陷 / 测试期缺陷 | ≤ 5% | 缺陷跟踪系统 |

### 8.2 测试报告与缺陷跟踪

| 项 | 规范 |
|----|------|
| 契约报告 | Pact Broker 的验证结果与交互差异报告，作为契约评审输入 |
| 覆盖率报告 | JaCoCo（后端）/ Jest（移动端）随 CI 归档，不达标即失败 |
| E2E 报告 | 场景级通过/失败、耗时、失败现场（日志/截图/DB dump） |
| 缺陷跟踪 | 缺陷必须关联：场景 ID、`request_id`、契约名、复现环境 |
| 评审节奏 | 每周质量评审：契约变更、E2E 失败、覆盖率趋势、缺陷漏出；测试日志/指标与 Structured-Logging-Format §2、Cloud-Backend-Microservices §4 对齐 |

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Quality Team |

---

*本文档是 SmartPose 集成与契约测试的核心规范，API 契约基础请参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 2（通用协议规范）和 Section 8（API 变更管理），依赖倒置与可测试性请参考 [Dependency-Inversion-and-Rules](../02-ARCH/Dependency-Inversion-and-Rules.md) Section 5（依赖注入规范）和 Section 6（依赖注入与测试），服务间通信请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 3（服务间通信与事件驱动），Java 测试规范请参考 [Java-Spring-Backend-Style](../03-ENGR/Java-Spring-Backend-Style.md) Section 9（测试规范），测试环境差异请参考 [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) Section 2.3（环境差异矩阵），镜像构建请参考 [Container-Image-Build-Standards](../04-OPER/Container-Image-Build-Standards.md) Section 3（镜像构建规范），日志格式请参考 [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) Section 2（日志格式规范）。*
