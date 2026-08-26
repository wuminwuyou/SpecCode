# SmartPose - 运维与部署：JVM 内存与 GC 调优

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) — Section 3.1 (K8s资源限制), Section 4.1 (配置总表), Section 5.2 (中间件内存配置约束)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2 (微服务详细设计), Section 5 (部署与扩展策略)
- [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) — Section 3 (最终选型决策), Section 3.5 (可观测性选型)
- [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) — Section 2.2 (线程池配置标准), Section 6 (可观测性)
- [Java-Spring-Backend-Style](../03-ENGR/Java-Spring-Backend-Style.md) — Section 2 (编码规范), Section 5 (服务层规范)
- [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) — Section 3.1 (各API延迟目标)
- [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) — Section 4 (测试场景设计)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端 JVM 内存与垃圾回收（GC）的调优标准，确保：
- 全部 Java 微服务在生产环境内存使用可预期、可治理，杜绝容器 OOMKilled
- JVM 堆、堆外与容器资源限制（Deployment-And-Resource-Limits Section 3.1）严格对齐
- 以 **G1 GC 为主、ZGC 按需评估** 的收集器选型，满足 Cloud-API-P99-Latency-SLA Section 3.1 的 P99 延迟目标
- 提供可复制的故障排查与调优方法，支撑容量演进与 HPA 扩缩容

### 1.2 JVM 内存模型与容器内存的关系

```
┌─────────────────────────── 容器 (Memory Limit = 硬上限) ───────────────────────────┐
│  ┌───────────────────────────── JVM 进程 RSS ─────────────────────────────┐        │
│  │  ┌──────────── 堆 Heap (-Xmx) ─────────────┐ ┌──── 堆外 Native ───────┐│        │
│  │  │  新生代 Eden│S0│S1   老年代 Old         │ │ Direct Buffer/NIO      ││        │
│  │  └─────────────────────────────────────────┘ │ 线程栈(-Xss×线程数)     ││        │
│  │  ┌─────────────────────────────────────────┐ │ Metaspace / CodeCache  ││        │
│  │  │  JVM 自身 + GC RSet/卡表 + JIT 缓冲      │ │ GC 内部结构             ││        │
│  │  └─────────────────────────────────────────┘ └────────────────────────┘│        │
│  └──────────────────────────────────────────────────────────────────────────┘        │
│  JVM RSS + 页缓存 + 临时文件 超过 Memory Limit → 容器 OOMKilled                      │
└────────────────────────────────────────────────────────────────────────────────────┘
```

**内存换算公式**（引用 Deployment-And-Resource-Limits Section 3.1）：

```
容器 Memory Limit  ≈ JVM Heap (-Xmx) + 堆外(Direct/NIO + 线程栈 + 元空间 + Code Cache)
                  + JVM 自身 + 安全余量
                  ≈ -Xmx × 1.5 ~ 2
```

> **约束**：JVM `-Xmx` 必须 ≤ 容器 Memory Limit × 0.5，防止 GC 前 OOMKill 与堆外内存耗尽竞态。

### 1.3 核心原则

| 原则 | 说明 |
|------|------|
| **堆与容器对齐** | `-Xmx` 以 Deployment §4.1 配置总表为唯一权威值，禁止脱离容器限制单独调整 |
| **堆外受控** | Direct Buffer、Metaspace、线程栈均显式设置上限，不依赖默认值 |
| **G1 优先** | 收集器默认 G1（JDK 17 默认），仅延迟敏感场景评估 ZGC |
| **指标驱动** | 一切调优以 GC 指标与 P99 延迟为依据，禁止凭经验盲调 |
| **最小改动** | 每次只改一个参数，压测回归通过后方可进入下一轮 |
| **可观测性内置** | 全部服务开启 GC 日志与 Micrometer JVM 指标，见 Section 7 |

---

## 2. 容器感知 JVM 配置

### 2.1 UseContainerSupport 与容器感知

SmartPose 全部后端服务运行于 Kubernetes 容器内（Cloud-Backend-Stack-Selection Section 3.4）。JDK 17
默认开启 `-XX:+UseContainerSupport`，JVM 在启动时读取 cgroup 内存/CPU 配额，将可用内存视为**容器上限**
而非宿主机内存，从而避免堆超配导致的 OOMKilled。

| 项 | 说明 |
|----|------|
| `-XX:+UseContainerSupport` | JDK 10+ 默认开启，显式保留以防升级回归 |
| cgroup 内存读取 | JVM 读取 `memory.max`（Memory Limit）作为"可用物理内存" |
| cgroup CPU 配额 | 由 `cpu.max`（CPU Limit）推导可用核数，影响 GC 线程与 ForkJoin 池大小 |
| 显式覆盖 | `-XX:ActiveProcessorCount` 固定 JVM 感知核数，规避 K8s 配额取整抖动 |

> **说明**：`-XX:ActiveProcessorCount` 不限制进程可用 CPU（由 cgroup 保证），仅控制 JVM 内部线程池
> 与 GC 并行线程数，保证跨环境行为确定。推荐取值见 Section 2.3。

### 2.2 基于容器上限的堆配置（MaxRAMPercentage）

未显式指定 `-Xmx` 时，JVM 按百分比自动推导堆上限：`MaxHeapSize = 容器可用内存 × MaxRAMPercentage`。

两种配置模式：

| 模式 | 使用场景 | 配置示例（Mem Limit 1Gi） |
|------|----------|---------------------------|
| **显式 `-Xmx`（推荐，权威）** | 业务微服务，与 Deployment §4.1 总表一一对应 | `-Xmx512m`，确定性最强 |
| **百分比模式** | API Gateway 等按容器自动伸缩的组件 | `-XX:MaxRAMPercentage=50.0` → 堆 ≈ 512Mi |

> **约束**：百分比模式必须满足 `MaxRAMPercentage ≤ 50.0`（与 `-Xmx ≤ Memory Limit × 0.5` 等价的堆外
> 留白规则）。一旦显式指定 `-Xmx`，百分比参数失效，二者不可同时作为堆上限依据。

### 2.3 关键 JVM 参数表

| 参数 | 推荐值 | 作用 |
|------|--------|------|
| `-XX:+UseContainerSupport` | 开启（默认） | 识别 cgroup 内存/CPU 上限 |
| `-XX:MaxRAMPercentage` | 50.0（百分比模式） | 堆上限 = 容器内存 × 50% |
| `-XX:InitialRAMPercentage` | 25.0 | 初始堆 = 容器内存 × 25%（避免启动即占满） |
| `-XX:MinRAMPercentage` | 25.0 | 容器内存 < 200MB 时的堆下限比例 |
| `-XX:ActiveProcessorCount` | 轻量服务=1；Pose/Market/Analytics=2 | 固定 GC 线程数与并行池规模 |
| `-XX:MaxHeapFreeRatio` / `-XX:MinHeapFreeRatio` | 70 / 20 | 堆自动伸缩边界，避免反复扩容 |
| `-XX:+ExitOnOutOfMemoryError` | 开启 | 堆 OOM 时进程直接退出，交还 K8s 重启 |
| `-XX:+HeapDumpOnOutOfMemoryError` | 开启 | OOM 时自动转储堆，路径见 Section 6.2 |
| `-XX:HeapDumpPath` | `/heapdumps/{service}.hprof` | 堆转储落盘路径（PVC 或临时卷） |
| `-Xlog:gc*` | `file=/logs/gc.log` | GC 日志开启，参数见 Section 6.4 |

---

## 3. JVM 堆内存配置

### 3.1 JVM堆内存配置

本小节是 JVM 堆内存的**唯一权威配置**，与 Deployment-And-Resource-Limits Section 4.1 配置总表完全一致。
堆占比标准为 **~33%**（`-Xmx ≈ Memory Limit × 1/3`），Analytics 因纯计算/批处理任务最高可达上限 50%。

| 服务 | Mem Limit | `-Xmx` | `-Xms` | `-XX:MaxMetaspaceSize` | `-XX:MaxDirectMemorySize` | 堆/限制占比 |
|------|-----------|--------|--------|------------------------|---------------------------|-------------|
| **API Gateway** | 1Gi | —（百分比 50%） | — | 256m | 256m | 50% |
| **Auth Service** | 768Mi | 256m | 256m | 128m | 64m | 33% |
| **User Service** | 768Mi | 256m | 256m | 128m | 64m | 33% |
| **Pose Service** | 1.5Gi | 512m | 512m | 256m | 128m | 33% |
| **Market Service** | 1.5Gi | 512m | 512m | 256m | 128m | 33% |
| **Sync Service** | 768Mi | 256m | 256m | 128m | 64m | 33% |
| **Analytics Service** | 2Gi | 1g | 1g | 256m | 256m | 50% |
| **Notification Service** | 384Mi | 128m | 128m | 128m | 32m | 33% |

**配置说明**：

- `-Xms = -Xmx`：避免堆扩容/缩容抖动带来的 GC 开销与延迟毛刺；若启动内存敏感可降为 `-Xmx × 0.5`。
- `-XX:MaxMetaspaceSize` 是**上限**而非预占内存，实际使用远低于上限（通常 30~80m）。
- API Gateway 不设固定 `-Xmx`，采用 `-XX:MaxRAMPercentage=50.0` 容器感知模式（Section 2.2），
  堆上限 ≈ 512Mi，其余 JVM 与堆外开销由 1Gi 限制覆盖。
- 任一服务调整 `-Xmx` 必须同步走变更审批并验证 `-Xmx ≤ Mem Limit × 0.5`。

**JAVA_OPTS 注入示例（Pose Service，Deployment 片段）**：

```yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: pose-service
  namespace: smartpose-core
spec:
  template:
    spec:
      containers:
        - name: pose-service-container
          image: registry.smartpose.com/smartpose/pose-service:release-1.0.0
          resources:
            requests: { cpu: 500m, memory: 1Gi }
            limits:   { cpu: 1000m, memory: 1.5Gi }
          env:
            - name: JAVA_OPTS
              value: >-
                -Xms512m -Xmx512m
                -XX:MaxMetaspaceSize=256m
                -XX:MaxDirectMemorySize=128m
                -XX:+UseContainerSupport
                -XX:ActiveProcessorCount=2
                -XX:+UseG1GC
                -XX:MaxGCPauseMillis=200
                -XX:G1HeapRegionSize=4m
                -XX:MaxNewSize=256m
                -XX:+HeapDumpOnOutOfMemoryError
                -XX:HeapDumpPath=/heapdumps/pose-heap.hprof
                -XX:+ExitOnOutOfMemoryError
                -Xlog:gc*:file=/logs/gc.log:time,uptime,level,tags:filecount=5,filesize=20m
```

---

## 4. 堆外内存管理

### 4.1 堆外内存组成与预算

堆外（Native Memory）不归 GC 管理，是容器 OOMKilled 的主要来源。预算规则：

| 堆外类别 | 分配来源 | 预算规则 | 典型风险 |
|----------|----------|----------|----------|
| **Direct Buffer/NIO** | Netty（Lettuce）、Kafka、ES 客户端、文件流 | 受 `-XX:MaxDirectMemorySize` 约束（默认 = `-Xmx`） | 默认过大，需显式收紧 |
| **线程栈** | Tomcat、各业务线程池 | 线程数 × `-Xss`（Linux x64 默认 1MB） | 线程池 max 过大导致栈溢出内存 |
| **Metaspace** | 类元数据、常量池、JIT 生成代码 | `-XX:MaxMetaspaceSize` 设上限 | 动态代理/反射过多导致扩容 |
| **Code Cache** | JIT 编译产物 | 默认 240MB 上限 | 频繁 JIT 时占用上升 |
| **GC 内部结构** | G1 RSet、卡表、TLAB 预留 | 随 Region 数与堆大小线性 | Region 过小导致 RSet 膨胀 |
| **JVM 自身** | glibc、malloc 分配器、permanent 类加载 | 通常 30~80MB | — |

**连接池与线程池内存预算**（对齐 Thread-Pool-And-Async-Constraint Section 2.2 与 Deployment §4.2）：

| 组件 | 内存估算 | 预算规则 |
|------|----------|----------|
| **数据库连接池（HikariCP）** | maxPoolSize=10 × 数据源数 ≈ 10~30MB | pool ≤ 10，连接超时 30s |
| **Redis 客户端（Lettuce）** | Netty Direct Buffer ≈ 10~20MB | 计入 MaxDirectMemorySize |
| **Kafka 客户端** | producer `buffer.memory`（默认 32MB）+ batch ≈ 32~64MB | 按服务调整，计入堆外 |
| **线程池栈内存** | io 100 + async 30 + cpu 16 + scheduled 10 + webhook 20 + Tomcat ≈ 线程数 × `-Xss` | Notification 等轻量服务须下调 Tomcat 线程上限 |

> **经验基准**：Pose/Market 峰值线程 ≈ 350~400 个，按 `-Xss` 1MB 估算栈内存 ≈ 350~400MB；Memory Limit
> 1.5Gi 减去堆 512m 后余量充足。Notification（384Mi）必须将 `server.tomcat.threads.max` 调至 50 以下，
> 否则栈内存将突破容器限制。

### 4.2 GC调优策略

GC 调优服从以下治理策略，与 Section 5（参数细节）和 Section 8（流程）配合：

| 策略 | 内容 |
|------|------|
| **目标驱动** | 先定义目标（P99 延迟、吞吐、GC 暂停），再选择参数，不追求"最佳配置" |
| **数据先行** | 以 Prometheus GC 指标与 GC 日志（Section 7）为唯一决策依据 |
| **先堆后堆外** | 优先保证 `-Xmx` 与容器限制匹配，再处理 Direct/Metaspace/线程栈 |
| **先暂停后吞吐** | 优先满足 `MaxGCPauseMillis` 暂停目标，吞吐优化在其后 |
| **参数即契约** | JVM 参数随 Chart 版本化（GitOps），调整必须走变更审批并在 staging 验证 |
| **与资源联动** | GC 参数调整不得破坏 `-Xmx ≤ Mem Limit × 0.5`，堆占比不可超出 Section 3.1 |

---

## 5. GC 选型与调优

### 5.1 G1GC 关键参数

G1 为 JDK 17 默认收集器，采用 Region 化堆 + 并发标记，在满足暂停目标的同时兼顾吞吐。关键参数：

| 参数 | 推荐值 | 作用 | 说明 |
|------|--------|------|------|
| `-XX:+UseG1GC` | 开启（默认） | 启用 G1 收集器 | 区域化(Region) + 并发标记，暂停可预测 |
| `-XX:MaxGCPauseMillis` | 200 | GC 停顿软目标 | 非硬性保证；延迟敏感服务可降至 100 |
| `-XX:G1HeapRegionSize` | 4m（堆 512m 档） | Region 大小 | 默认自适应；须为 2 的幂，Region 数量 ≈ 128~2048 |
| `-XX:MaxNewSize` | 堆 × 0.5 | 新生代上限 | 防止年轻代过度扩张，控制混合回收节奏 |
| `-XX:SurvivorRatio` | 8（默认） | Eden/Survivor 比例 | G1 主要靠自适应，改动须压测验证 |
| `-XX:G1RSetUpdatingPauseTimePercent` | 5 | RSet 更新占暂停时间比例 | RSet 过大导致 mixed GC 变慢 |
| `-XX:+AlwaysPreTouch` | 可选 | 启动时预触碰堆 | 减少运行期缺页停顿，代价是启动变慢 |

**RSet 调优说明**：G1 通过 Remembered Set 记录跨 Region 引用。RSet 过大的典型症状为 mixed GC 阶段
暂停突增、堆外内存膨胀。调优手段依次为：增大 `-XX:G1HeapRegionSize`（Region 变少 → RSet 缩小）、
收紧 `-XX:MaxGCPauseMillis`、观察 GC 日志中 RSet 统计（Section 6.4），最后才考虑
`-XX:G1NewSizePercent` / `-XX:G1MaxNewSizePercent` 控制年轻代扩张。

### 5.2 各服务 GC 参数表

| 服务 | 收集器 | MaxGCPauseMillis | G1HeapRegionSize | MaxNewSize | SurvivorRatio | 备注 |
|------|--------|------------------|------------------|-----------|---------------|------|
| **API Gateway** | G1 | 100 | 8m | 256m | 8 | 延迟敏感，路由转发路径 |
| **Auth Service** | G1 | 200 | 4m | 128m | 8 | 登录/签发为低频但关键 |
| **User Service** | G1 | 200 | 4m | 128m | 8 | — |
| **Pose Service** | G1 | 200 | 4m | 256m | 8 | 离线包打包偶发大对象 |
| **Market Service** | G1 | 200 | 4m | 256m | 8 | 订单批量导入场景 |
| **Sync Service** | G1 | 200 | 4m | 128m | 8 | WebSocket 长连接，暂停敏感 |
| **Analytics Service** | G1 | 200 | 8m | 512m | 8 | 1g 堆，批量聚合大对象多 |
| **Notification Service** | G1 | 200 | 2m | 64m | 8 | 128m 小堆，Region 取 2m |

> G1HeapRegionSize 取值原则：保证 Region 数量落在 128~2048 之间（过大浪费标记内存，过小 RSet 膨胀）。
> 例如堆 256m → 2m×128 或 4m×64；堆 512m → 4m×128；堆 1g → 8m×128。

### 5.3 ZGC 选型评估（可选）

对 API Gateway / Sync Service 等 P99 延迟目标严苛的场景，评估 **ZGC**（`-XX:+UseZGC`，JDK 17 支持）：

| 维度 | G1（默认） | ZGC（评估） |
|------|-----------|-------------|
| 暂停时间 | 通常 10~100ms | < 1ms（可预测） |
| 吞吐 | 高 | 略低（并发标记开销） |
| 内存开销 | 低 | 高（着色指针 + 多重映射，额外约 5~15%） |
| 适用 | 全部业务服务 | 仅延迟敏感、堆较稳的服务 |

**评估门槛**：连续压测中 major GC 暂停 P99 > 200ms 且无法通过 G1 参数收敛时，申请 ZGC 专项评估，
由运维评审后试点上线。评估期间必须监控堆使用率（ZGC 下堆水位偏高属正常，须调整告警阈值）。

---

## 6. 故障与调优案例

### 6.1 案例一：Full GC 频繁

**现象**：Prometheus 显示 `jvm_gc_pause_seconds_count`（major）在 10 分钟内 > 2 次，接口 P99 飙升至 > 1s。

**排查步骤**：

| 步骤 | 操作 | 工具 |
|------|------|------|
| 1 | 观察堆使用率与老年代水位 | Grafana JVM Memory 面板 |
| 2 | 定位 GC 日志中 major GC 触发原因 | `jstat -gcutil <pid> 1000` / GC 日志 |
| 3 | 检查 Metaspace 是否逼近上限 | `jstat -gcutil` 中 M 列 |
| 4 | 检查大对象分配（G1 下 > 50% Region 即 humongous） | GC 日志 `humongous` 标记 |
| 5 | 检查堆外 Direct 使用是否异常 | `jcmd <pid> VM.native_memory` |

**根因与处置**：多为 Metaspace 动态生成（MyBatis/Hibernate 代理）或大对象持续进入老年代。处置为
收紧 `MaxMetaspaceSize`、增大 `G1HeapRegionSize`、对离线包打包等大对象路径做池化复用。

### 6.2 案例二：OOM 分析与堆转储

`-XX:+HeapDumpOnOutOfMemoryError` 会在堆 OOM 时自动生成 `.hprof`。分析流程：

```
OOM 事件 → K8s 重启并保留 PVC 内堆转储
  → jmap -dump:format=b,file=xxx.hprof <pid>（或取自动转储文件）
  → MAT（Eclipse MAT）Dominator Tree 定位泄漏对象（缓存、未关闭的连接等）
  → GCViewer 复核 GC 日志（Section 6.4）判定"泄漏 vs 容量不足"
  → 处置：修复泄漏 或 提升 -Xmx（同步评估容器 Mem Limit）
```

### 6.3 案例三：K8s OOMKilled 排查

**现象**：Pod `Restart Reason = OOMKilled`，但堆使用率始终低于 60%——堆外内存耗尽。

| 排查项 | 方法 |
|--------|------|
| 确认是否为堆 OOM | 无 `.hprof` 生成、`ExitOnOutOfMemoryError` 未触发 → 非堆 OOM |
| 检查 Direct Buffer | `jcmd <pid> VM.native_memory` 的 Internal/Direct 区域 |
| 检查线程数 | `jstack <pid>` 统计线程数 × `-Xss` 估算栈内存 |
| 检查客户端缓冲 | Kafka producer `buffer.memory`、ES/Nettty Direct 是否超 MaxDirectMemorySize |
| 检查容器实际 RSS | `kubectl top pod` + cgroup `memory.current` 对比，核对 `-Xmx ≤ Mem Limit × 0.5` |

> **根因**：多数为 `MaxDirectMemorySize` 默认 = `-Xmx` 导致堆外失控，或线程池 max 过大叠加默认 1MB
> `-Xss`。按 Section 3.1 / 4.1 的显式上限配置即可根治。

### 6.4 常用诊断命令速查表

| 命令 | 用途 |
|------|------|
| `jstat -gcutil <pid> 1000` | 实时堆各分区与 GC 累计统计 |
| `jmap -heap <pid>` | 堆配置与分区概要 |
| `jmap -dump:format=b,file=x.hprof <pid>` | 手动堆转储 |
| `jcmd <pid> GC.heap_info` | 堆信息（含 humongous 统计） |
| `jcmd <pid> VM.native_memory summary` | 原生内存（堆外）分布，需 `-XX:NativeMemoryTracking=summary` |
| `jstack <pid> \| grep -c '^"'` | 线程总数估算 |
| `jmap -clstats <pid>` | Metaspace 类加载统计 |
| GCViewer（解析 `-Xlog:gc*`） | GC 日志可视化，定位暂停与吞吐瓶颈 |

GC 日志统一配置（写入 PVC，轮转保留）：

```
-Xlog:gc*:file=/logs/gc.log:time,uptime,level,tags:filecount=5,filesize=20m
```

---

## 7. GC 可观测性

### 7.1 Prometheus JVM GC 指标

SmartPose 通过 Micrometer + Prometheus 暴露 JVM 指标（Cloud-Backend-Stack-Selection Section 3.5）：

| 指标 | 含义 | 关键标签 |
|------|------|----------|
| `jvm_gc_pause_seconds_count` | GC 暂停次数（累计） | `action`（end of minor/major GC）, `cause`, `gc` |
| `jvm_gc_pause_seconds_sum` | GC 暂停总耗时（累计） | 同上 |
| `jvm_gc_pause_seconds_max` | 窗口内最大暂停（Gauge） | 同上 |
| `jvm_gc_live_data_size_bytes` | 老年代存活数据量 | 内存泄漏判据 |
| `jvm_gc_max_data_size_bytes` | 老年代最大容量 | — |
| `jvm_gc_memory_allocated_bytes_total` | 分配速率（累计） | 分配压力判据 |
| `jvm_gc_memory_promoted_bytes_total` | 晋升速率（累计） | 晋升压力判据 |
| `jvm_memory_used_bytes{area="heap"}` | 堆使用量 | `id`（Eden/Survivor/Old） |
| `jvm_memory_used_bytes{area="nonheap"}` | 非堆使用量 | `id`（Metaspace/Code Cache） |
| `jvm_buffer_memory_used_bytes` | Direct Buffer 使用量 | `id`（direct/mapped） |

### 7.2 Grafana 面板

在 Grafana 建立 **"JVM GC 总览"** 面板组，覆盖：

| 面板 | 数据源 | 说明 |
|------|--------|------|
| 堆使用率（按分区） | `jvm_memory_used_bytes` | Eden/Survivor/Old 分色堆叠 |
| GC 暂停分布 | `jvm_gc_pause_seconds` histogram | minor/major 分色，P50/P95/P99 计算 |
| GC 频率 | `rate(jvm_gc_pause_seconds_count[5m])` | minor/major 分别展示 |
| 晋升与分配速率 | `rate(jvm_gc_memory_promoted_bytes_total[5m])` | 晋升突增 = 新生代过小 |
| Direct Buffer 使用 | `jvm_buffer_memory_used_bytes` | 对比 MaxDirectMemorySize 上限线 |
| Metaspace 使用率 | `jvm_memory_used_bytes{id="Metaspace"}` | 对比 MaxMetaspaceSize 上限线 |

### 7.3 告警阈值

| 告警规则 | 阈值 | 级别 |
|----------|------|------|
| major GC 暂停 P99 | > 200ms 持续 15 分钟 | WARN |
| major GC 暂停 P99 | > 500ms 持续 5 分钟 | CRITICAL |
| Full GC（major）次数 | > 2 次 / 10 分钟 | WARN |
| 堆使用率 | > 80% 持续 15 分钟 | WARN |
| 堆使用率 | > 90% 持续 10 分钟 | CRITICAL |
| Metaspace 使用率 | > 80% | WARN |
| Direct Buffer 使用 | > 60% × MaxDirectMemorySize | WARN |
| 老年代存活数据（live data） | 持续上升 24h 无回落 | WARN（疑似泄漏） |
| 容器 OOMKilled | Pod 重启原因为 OOMKilled | CRITICAL |

**Prometheus 规则示例（heap 使用率）**：

```yaml
groups:
  - name: smartpose-jvm-alerts
    rules:
      - alert: JVMHeapUsageHigh
        expr: |
          jvm_memory_used_bytes{area="heap"}
            / jvm_memory_max_bytes{area="heap"} > 0.8
        for: 15m
        labels:
          severity: warning
        annotations:
          summary: "{{ $labels.pod }} 堆使用率超过 80%"
```

---

## 8. 调优流程

### 8.1 调优闭环

调优遵循 **容量评估 → 基线 → 压测 → 参数调整 → 回归** 闭环，压测场景引用
Load-And-Stress-Testing-Suite Section 4（测试场景设计），验收目标引用
Cloud-API-P99-Latency-SLA Section 3.1（各API延迟目标）：

```
容量评估（Mem Limit / -Xmx 对齐 Deployment §4.1）
  → 基线采集（staging 运行 24h，记录 GC 指标与 P99）
  → 压测（峰值 QPS × 1.25，观察暂停/堆水位/错误率）
  → 参数调整（单变量、最小改动，回填 Section 5.2 参数表）
  → 回归（全链路 P99、GC pause、堆水位、OOMKilled=0）
  → 通过 → 变更审批发布；未通过 → 回退参数重测
```

### 8.2 分步流程与验收

| 阶段 | 输入 | 输出 | 通过标准 |
|------|------|------|----------|
| **容量评估** | 峰值 QPS、响应延迟目标 | 各服务 `-Xmx` 与 Mem Limit 建议 | `-Xmx ≤ Mem Limit × 0.5` |
| **基线采集** | staging 运行 24h 指标 | GC 暂停、堆水位基线 | 无 CRITICAL 告警 |
| **压测** | Load-And-Stress-Testing-Suite §4 场景 | GC 暂停与 P99 实测 | 满足 Cloud-API-P99-Latency-SLA §3.1 |
| **参数调整** | 压测结论 | 更新 Section 5.2 参数表 | 单变量改动，记录依据 |
| **回归** | 同规模复测 + 全链路 | 对比基线 | GC 暂停 P99 ≤ 200ms，OOMKilled = 0 |

**发布要求**：任何 JVM 参数变更须与 Deployment-And-Resource-Limits 的资源配置同步提交，经运维评审后
进入部署流水线，staging 全量回归通过方可上生产。

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Operations Team |

---

*本文档是 SmartPose 云端后端 JVM 内存与 GC 调优的核心规范，资源限制请参考 [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) Section 3.1（K8s资源限制）和 Section 4.1（配置总表），微服务架构请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2（微服务详细设计），技术栈选型请参考 [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) Section 3（最终选型决策），线程池约束请参考 [Thread-Pool-And-Async-Constraint](../03-ENGR/Thread-Pool-And-Async-Constraint.md) Section 2.2（线程池配置标准），性能目标请参考 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1（各API延迟目标），压测场景请参考 [Load-And-Stress-Testing-Suite](../05-QUAL/Load-And-Stress-Testing-Suite.md) Section 4（测试场景设计）。*
