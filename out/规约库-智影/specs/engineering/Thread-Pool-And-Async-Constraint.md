# SmartPose - 工程规范：线程池与异步约束

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Cloud-Backend-Microservices](./Cloud-Backend-Microservices.md) — Section 2 (微服务详细设计), Section 3.1 (同步通信)
- [Cloud-Backend-Stack-Selection](./Cloud-Backend-Stack-Selection.md) — Section 3 (最终选型决策)
- [Memory-And-GC-Tuning](../04-OPER/Memory-And-GC-Tuning.md) — Section 3.1 (JVM堆内存配置)
- [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) — Section 3.1 (各API延迟目标)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端微服务的线程池配置与异步编程约束，确保：
- 线程资源合理利用，避免耗尽
- 异步任务正确执行，不丢失
- 高并发下系统稳定，延迟可控
- 线程安全，避免竞态条件

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **隔离原则** | 不同业务使用独立线程池，避免相互影响 |
| **有界队列** | 线程池使用有界队列，防止内存溢出 |
| **拒绝策略明确** | 明确配置拒绝策略，防止任务丢失 |
| **异步边界清晰** | 同步调用和异步调用边界明确，文档清晰 |
| **可观测性** | 线程池指标可监控，便于排查问题 |

---

## 2. 线程池分类与用途

### 2.1 线程池分类

| 线程池名称 | 用途 | 关联服务 | 优先级 |
|-----------|------|----------|--------|
| **`ioThreadPool`** | IO 密集型任务 (数据库查询、外部 API 调用) | 所有服务 | 高 |
| **`cpuThreadPool`** | CPU 密集型任务 (计算、数据处理) | 分析服务 | 高 |
| **`asyncTaskThreadPool`** | 异步后台任务 (事件发布、日志写入) | 所有服务 | 中 |
| **`scheduledThreadPool`** | 定时/延迟任务 (定时同步、清理) | 同步服务 | 中 |
| **`webhookThreadPool`** | 外部 Webhook 调用 | 通知服务 | 低 |

### 2.2 线程池配置标准

```yaml
# application.yml 线程池配置
thread-pool:
  io:
    core-size: 20
    max-size: 100
    queue-capacity: 200
    keep-alive: 60
    thread-name-prefix: "io-pool-"
  cpu:
    core-size: 8
    max-size: 16
    queue-capacity: 100
    keep-alive: 30
    thread-name-prefix: "cpu-pool-"
  async:
    core-size: 10
    max-size: 30
    queue-capacity: 500
    keep-alive: 30
    thread-name-prefix: "async-pool-"
  scheduled:
    core-size: 4
    max-size: 10
    queue-capacity: 50
    keep-alive: 30
    thread-name-prefix: "scheduled-pool-"
  webhook:
    core-size: 5
    max-size: 20
    queue-capacity: 100
    keep-alive: 30
    thread-name-prefix: "webhook-pool-"
```

---

## 3. 线程池配置实现

### 3.1 线程池配置类

```java
package com.smartpose.common.config;

import lombok.extern.slf4j.Slf4j;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.scheduling.annotation.EnableAsync;
import org.springframework.scheduling.annotation.EnableScheduling;
import org.springframework.scheduling.concurrent.ThreadPoolTaskExecutor;
import org.springframework.scheduling.concurrent.ThreadPoolTaskScheduler;

import java.util.concurrent.RejectedExecutionHandler;
import java.util.concurrent.ThreadPoolExecutor;

/**
 * 线程池配置类
 */
@Slf4j
@Configuration
@EnableAsync
@EnableScheduling
public class ThreadPoolConfig {

    // ==================== IO 线程池 ====================
    @Value("${thread-pool.io.core-size:20}")
    private int ioCoreSize;

    @Value("${thread-pool.io.max-size:100}")
    private int ioMaxSize;

    @Value("${thread-pool.io.queue-capacity:200}")
    private int ioQueueCapacity;

    @Value("${thread-pool.io.keep-alive:60}")
    private int ioKeepAlive;

    @Bean(name = "ioThreadPool")
    public ThreadPoolTaskExecutor ioThreadPool() {
        ThreadPoolTaskExecutor executor = new ThreadPoolTaskExecutor();
        executor.setCorePoolSize(ioCoreSize);
        executor.setMaxPoolSize(ioMaxSize);
        executor.setQueueCapacity(ioQueueCapacity);
        executor.setKeepAliveSeconds(ioKeepAlive);
        executor.setThreadNamePrefix("io-pool-");
        executor.setRejectedExecutionHandler(new CallerRunsPolicyWithLog("IO"));
        executor.setWaitForTasksToCompleteOnShutdown(true);
        executor.setAwaitTerminationSeconds(30);
        executor.initialize();

        log.info("IO ThreadPool initialized: core={}, max={}, queue={}",
                ioCoreSize, ioMaxSize, ioQueueCapacity);
        return executor;
    }

    // ==================== CPU 线程池 ====================
    @Bean(name = "cpuThreadPool")
    public ThreadPoolTaskExecutor cpuThreadPool(
            @Value("${thread-pool.cpu.core-size:8}") int coreSize,
            @Value("${thread-pool.cpu.max-size:16}") int maxSize,
            @Value("${thread-pool.cpu.queue-capacity:100}") int queueCapacity,
            @Value("${thread-pool.cpu.keep-alive:30}") int keepAlive) {

        ThreadPoolTaskExecutor executor = new ThreadPoolTaskExecutor();
        executor.setCorePoolSize(coreSize);
        executor.setMaxPoolSize(maxSize);
        executor.setQueueCapacity(queueCapacity);
        executor.setKeepAliveSeconds(keepAlive);
        executor.setThreadNamePrefix("cpu-pool-");
        executor.setRejectedExecutionHandler(new CallerRunsPolicyWithLog("CPU"));
        executor.setWaitForTasksToCompleteOnShutdown(true);
        executor.setAwaitTerminationSeconds(30);
        executor.initialize();

        log.info("CPU ThreadPool initialized: core={}, max={}, queue={}",
                coreSize, maxSize, queueCapacity);
        return executor;
    }

    // ==================== 异步任务线程池 ====================
    @Bean(name = "asyncTaskThreadPool")
    public ThreadPoolTaskExecutor asyncTaskThreadPool(
            @Value("${thread-pool.async.core-size:10}") int coreSize,
            @Value("${thread-pool.async.max-size:30}") int maxSize,
            @Value("${thread-pool.async.queue-capacity:500}") int queueCapacity,
            @Value("${thread-pool.async.keep-alive:30}") int keepAlive) {

        ThreadPoolTaskExecutor executor = new ThreadPoolTaskExecutor();
        executor.setCorePoolSize(coreSize);
        executor.setMaxPoolSize(maxSize);
        executor.setQueueCapacity(queueCapacity);
        executor.setKeepAliveSeconds(keepAlive);
        executor.setThreadNamePrefix("async-pool-");
        executor.setRejectedExecutionHandler(new CallerRunsPolicyWithLog("ASYNC"));
        executor.setWaitForTasksToCompleteOnShutdown(true);
        executor.setAwaitTerminationSeconds(60);
        executor.initialize();

        log.info("Async ThreadPool initialized: core={}, max={}, queue={}",
                coreSize, maxSize, queueCapacity);
        return executor;
    }

    // ==================== 定时任务线程池 ====================
    @Bean(name = "scheduledThreadPool")
    public ThreadPoolTaskScheduler scheduledThreadPool(
            @Value("${thread-pool.scheduled.core-size:4}") int poolSize) {

        ThreadPoolTaskScheduler scheduler = new ThreadPoolTaskScheduler();
        scheduler.setPoolSize(poolSize);
        scheduler.setThreadNamePrefix("scheduled-pool-");
        scheduler.setErrorHandler(throwable ->
                log.error("Scheduled task execution error", throwable));
        scheduler.initialize();

        log.info("Scheduled ThreadPool initialized: poolSize={}", poolSize);
        return scheduler;
    }

    // ==================== 自定义拒绝策略 ====================
    private static class CallerRunsPolicyWithLog implements RejectedExecutionHandler {

        private final String poolName;

        public CallerRunsPolicyWithLog(String poolName) {
            this.poolName = poolName;
        }

        @Override
        public void rejectedExecution(Runnable r, ThreadPoolExecutor executor) {
            log.warn("{} ThreadPool is saturated, falling back to caller thread. " +
                    "Active: {}, Queue: {}, Completed: {}",
                    poolName,
                    executor.getActiveCount(),
                    executor.getQueue().size(),
                    executor.getCompletedTaskCount());
            r.run();
        }
    }
}
```

### 3.2 线程池使用示例

```java
package com.smartpose.pose.service.impl;

import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.beans.factory.annotation.Qualifier;
import org.springframework.scheduling.annotation.Async;
import org.springframework.stereotype.Service;

import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ThreadPoolTaskExecutor;

@Slf4j
@Service
@RequiredArgsConstructor
public class AsyncPoseService {

    @Qualifier("ioThreadPool")
    private final ThreadPoolTaskExecutor ioThreadPool;

    @Qualifier("asyncTaskThreadPool")
    private final ThreadPoolTaskExecutor asyncTaskThreadPool;

    /**
     * 异步发布姿势更新事件 — 使用 @Async 注解
     */
    @Async("asyncTaskThreadPool")
    public void publishPoseUpdatedEvent(UUID poseId, String action) {
        log.info("Publishing pose updated event: poseId={}, action={}", poseId, action);
        // 发送 Kafka 事件...
    }

    /**
     * 异步处理批量姿势导入 — 使用 CompletableFuture
     */
    public CompletableFuture<Integer> batchImportPosesAsync(List<PoseImportRequest> requests) {
        return CompletableFuture.supplyAsync(() -> {
            log.info("Batch importing {} poses", requests.size());
            int count = 0;
            for (PoseImportRequest request : requests) {
                try {
                    poseService.createPose(request);
                    count++;
                } catch (Exception e) {
                    log.error("Failed to import pose: {}", request.getName(), e);
                }
            }
            return count;
        }, ioThreadPool);
    }

    /**
     * 异步调用外部服务
     */
    public CompletableFuture<ExternalResponse> callExternalServiceAsync(String url, Object payload) {
        return CompletableFuture.supplyAsync(() -> {
            try {
                log.info("Calling external service: {}", url);
                return restTemplate.postForObject(url, payload, ExternalResponse.class);
            } catch (Exception e) {
                log.error("External service call failed: {}", url, e);
                throw new RuntimeException("External service call failed", e);
            }
        }, ioThreadPool);
    }
}
```

---

## 4. 异步编程规范

### 4.1 @Async 使用规范

```java
// ✅ 正确：异步方法返回 void 或 Future
@Async("asyncTaskThreadPool")
public void sendNotification(String userId, String message) {
    // 异步执行，不关心返回结果
}

@Async("asyncTaskThreadPool")
public CompletableFuture<NotificationResult> sendNotificationAsync(String userId, String message) {
    // 异步执行，返回 CompletableFuture
    NotificationResult result = notificationService.send(userId, message);
    return CompletableFuture.completedFuture(result);
}

// ❌ 避免：异步方法直接返回对象（会被忽略）
@Async("asyncTaskThreadPool")
public NotificationResult sendNotification(String userId, String message) {
    // 调用者拿不到返回值
    return notificationService.send(userId, message);
}

// ❌ 避免：同类的内部方法调用 @Async (不会生效)
public void someMethod() {
    // 注意：this.sendNotification() 不会触发异步代理
    this.sendNotification(userId, message);
}
```

### 4.2 CompletableFuture 链式处理

```java
/**
 * 异步编排示例：并行获取姿势详情和统计信息
 */
public CompletableFuture<PoseDetailDTO> getPoseDetailAsync(UUID poseId) {
    // 并行执行三个异步任务
    CompletableFuture<PoseEntity> poseFuture =
            CompletableFuture.supplyAsync(() -> poseRepository.findById(poseId).orElse(null), ioThreadPool);

    CompletableFuture<Long> viewCountFuture =
            CompletableFuture.supplyAsync(() -> analyticsService.getViewCount(poseId), ioThreadPool);

    CompletableFuture<List<ReviewEntity>> reviewsFuture =
            CompletableFuture.supplyAsync(() -> reviewRepository.findByPoseId(poseId, PageRequest.of(0, 10)), ioThreadPool);

    // 组合所有结果
    return CompletableFuture.allOf(poseFuture, viewCountFuture, reviewsFuture)
            .thenApplyAsync(v -> {
                PoseEntity pose = poseFuture.join();
                Long viewCount = viewCountFuture.join();
                List<ReviewEntity> reviews = reviewsFuture.join();

                return PoseDetailDTO.builder()
                        .pose(pose)
                        .viewCount(viewCount)
                        .topReviews(reviews)
                        .build();
            }, asyncTaskThreadPool)
            .exceptionally(throwable -> {
                log.error("Failed to get pose detail for {}", poseId, throwable);
                throw new RuntimeException("Failed to get pose detail", throwable);
            });
}
```

---

## 5. 线程安全规范

### 5.1 线程安全原则

| 原则 | 说明 | 示例 |
|------|------|------|
| **无状态设计** | 服务尽量设计为无状态，避免共享可变状态 | `@Service` 类不定义实例变量 |
| **不可变对象** | 使用不可变对象传递数据 | `@Value` 或 `record` 类 |
| **同步容器** | 使用 `ConcurrentHashMap` 替代 `HashMap` | `Map<String, Object> cache = new ConcurrentHashMap<>()` |
| **原子操作** | 使用 `Atomic*` 类或锁 | `AtomicInteger counter` |
| **安全发布** | 确保对象完全构造后再发布 | 避免构造器中暴露 `this` |

### 5.2 线程安全示例

```java
// ✅ 正确：无状态服务（推荐）
@Service
public class PoseService {
    // 只依赖注入的 Repository，无实例变量
    private final PoseRepository poseRepository;

    public PoseService(PoseRepository poseRepository) {
        this.poseRepository = poseRepository;
    }

    public PoseEntity getPose(UUID id) {
        return poseRepository.findById(id).orElse(null);
    }
}

// ✅ 正确：使用 ConcurrentHashMap 作为缓存
@Service
public class CacheService {
    private final Map<String, Object> cache = new ConcurrentHashMap<>();

    public void put(String key, Object value) {
        cache.put(key, value);
    }

    public Object get(String key) {
        return cache.get(key);
    }
}

// ✅ 正确：使用原子类计数
@Component
public class RequestCounter {
    private final AtomicInteger counter = new AtomicInteger(0);

    public int incrementAndGet() {
        return counter.incrementAndGet();
    }

    public int get() {
        return counter.get();
    }
}

// ❌ 避免：共享可变状态
@Service
public class BadPoseService {
    private int processedCount = 0;  // 危险：多线程共享

    public void process() {
        processedCount++;  // 非原子操作，可能丢失更新
        // ...
    }
}

// ❌ 避免：使用普通 Map 作为缓存
private final Map<String, Object> cache = new HashMap<>();  // 非线程安全
```

---

## 6. 可观测性

### 6.1 线程池指标暴露

```java
package com.smartpose.common.monitoring;

import io.micrometer.core.instrument.MeterRegistry;
import io.micrometer.core.instrument.binder.jvm.ExecutorServiceMetrics;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.scheduling.concurrent.ThreadPoolTaskExecutor;

import jakarta.annotation.PostConstruct;
import java.util.concurrent.ThreadPoolExecutor;

@Configuration
public class ThreadPoolMetrics {

    @Bean
    public ExecutorServiceMetrics ioThreadPoolMetrics(
            ThreadPoolTaskExecutor ioThreadPool,
            MeterRegistry registry) {

        return ExecutorServiceMetrics.monitor(
                registry,
                ioThreadPool.getThreadPoolExecutor(),
                "io.pool",
                "type", "io"
        );
    }

    @Bean
    public ExecutorServiceMetrics cpuThreadPoolMetrics(
            ThreadPoolTaskExecutor cpuThreadPool,
            MeterRegistry registry) {

        return ExecutorServiceMetrics.monitor(
                registry,
                cpuThreadPool.getThreadPoolExecutor(),
                "cpu.pool",
                "type", "cpu"
        );
    }
}

// 自定义监控指标
@Component
public class ThreadPoolMonitor {

    private final Map<String, ThreadPoolTaskExecutor> executors;

    @Scheduled(fixedDelay = 60000)  // 每分钟采集一次
    public void collectMetrics() {
        for (Map.Entry<String, ThreadPoolTaskExecutor> entry : executors.entrySet()) {
            String name = entry.getKey();
            ThreadPoolExecutor pool = entry.getValue().getThreadPoolExecutor();

            log.debug("ThreadPool[{}] - Active: {}, Core: {}, Max: {}, Queue: {}, Completed: {}",
                    name,
                    pool.getActiveCount(),
                    pool.getCorePoolSize(),
                    pool.getMaximumPoolSize(),
                    pool.getQueue().size(),
                    pool.getCompletedTaskCount());
        }
    }
}
```

### 6.2 告警阈值

| 指标 | 告警阈值 | 告警级别 |
|------|----------|----------|
| IO 线程池队列深度 | > 150 (75% 队列容量) | WARN |
| IO 线程池队列深度 | > 190 (95% 队列容量) | CRITICAL |
| CPU 线程池队列深度 | > 75 (75% 队列容量) | WARN |
| 活跃线程数 / 最大线程数 | > 80% | WARN |
| 异步任务拒绝次数 | > 10 次/分钟 | WARN |
| 线程池任务平均等待时间 | > 1000ms | WARN |

---

## 7. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 线程池与异步约束的核心规范，微服务架构请参考 [Cloud-Backend-Microservices](./Cloud-Backend-Microservices.md) Section 2（微服务详细设计），技术栈选型请参考 [Cloud-Backend-Stack-Selection](./Cloud-Backend-Stack-Selection.md) Section 3（最终选型决策），性能目标请参考 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1（各API延迟目标）。*