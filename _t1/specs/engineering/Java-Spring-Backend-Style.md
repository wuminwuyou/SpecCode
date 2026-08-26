# SmartPose - 工程规范：Java Spring 后端编码风格

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Cloud-Backend-Microservices](./Cloud-Backend-Microservices.md) — Section 2 (微服务详细设计), Section 3 (服务间通信)
- [Cloud-Backend-Stack-Selection](./Cloud-Backend-Stack-Selection.md) — Section 2 (候选技术栈评估), Section 3 (最终选型决策)
- [Memory-And-GC-Tuning](../04-OPER/Memory-And-GC-Tuning.md) — Section 3.1 (JVM堆内存配置)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端 Java Spring 微服务的编码风格与规范，确保：
- 代码风格统一，可读性强
- 遵循 Spring Boot 最佳实践
- 微服务间 API 契约清晰
- 代码可测试、可维护

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **约定优于配置** | 遵循 Spring Boot 默认约定，减少配置代码 |
| **分层清晰** | Controller → Service → Repository 分层明确，职责单一 |
| **依赖注入优先** | 使用构造器注入，避免字段注入 |
| **面向接口编程** | 服务层定义接口，便于测试和替换 |
| **API 优先设计** | 先定义 API 契约，再实现业务逻辑 |

---

## 2. 项目结构与包命名

### 2.1 标准项目结构

```
src/
├── main/
│   ├── java/
│   │   └── com/
│   │       └── smartpose/
│   │           └── {service-name}/
│   │               ├── SmartposeApplication.java          # Spring Boot 启动类
│   │               ├── controller/                        # 控制器层
│   │               │   ├── PoseController.java
│   │               │   ├── AuthController.java
│   │               │   └── ... (其他 Controller)
│   │               ├── service/                           # 服务层
│   │               │   ├── PoseService.java              # 接口
│   │               │   ├── impl/
│   │               │   │   └── PoseServiceImpl.java     # 实现
│   │               ├── repository/                        # 数据访问层
│   │               │   ├── PoseRepository.java
│   │               │   └── ... (其他 Repository)
│   │               ├── model/                             # 数据模型
│   │               │   ├── dto/                          # 数据传输对象 (API 契约)
│   │               │   │   ├── PoseRequest.java
│   │               │   │   ├── PoseResponse.java
│   │               │   │   └── ... (其他 DTO)
│   │               │   ├── entity/                       # JPA 实体
│   │               │   │   ├── PoseEntity.java
│   │               │   │   └── ... (其他 Entity)
│   │               │   └── enums/                        # 枚举定义
│   │               │       ├── PoseType.java
│   │               │       └── ... (其他 Enum)
│   │               ├── config/                            # 配置类
│   │               │   ├── SecurityConfig.java
│   │               │   ├── RedisConfig.java
│   │               │   └── ... (其他 Config)
│   │               ├── exception/                         # 异常定义
│   │               │   ├── GlobalExceptionHandler.java
│   │               │   ├── BusinessException.java
│   │               │   └── ... (其他 Exception)
│   │               └── util/                              # 工具类
│   │                   ├── JwtUtil.java
│   │                   └── ... (其他 Util)
│   └── resources/
│       ├── application.yml                               # Spring Boot 配置
│       ├── application-dev.yml                           # 开发环境配置
│       ├── application-prod.yml                          # 生产环境配置
│       └── db/
│           └── migration/                                # Flyway 迁移脚本
│               ├── V1__init.sql
│               └── V2__add_marketplace.sql
└── test/
    └── java/
        └── com/
            └── smartpose/
                └── {service-name}/
                    ├── controller/
                    ├── service/
                    └── repository/
```

### 2.2 包命名规范

| 包名 | 用途 | 示例 |
|------|------|------|
| `controller` | REST API 端点定义 | `PoseController` |
| `service` | 业务逻辑接口 | `PoseService` |
| `service.impl` | 业务逻辑实现 | `PoseServiceImpl` |
| `repository` | 数据访问接口 (JPA) | `PoseRepository` |
| `model.dto` | 数据传输对象 (请求/响应) | `PoseRequest` |
| `model.entity` | JPA 实体类 | `PoseEntity` |
| `model.enums` | 枚举类型 | `PoseType` |
| `config` | Spring 配置类 | `SecurityConfig` |
| `exception` | 异常定义与处理 | `BusinessException` |
| `util` | 工具类 | `JwtUtil` |

---

## 3. 命名规范

| 类型 | 命名规范 | 示例 |
|------|----------|------|
| 类名 (PascalCase) | 名词，描述实体或概念 | `PoseController`, `PoseService` |
| 接口名 (PascalCase) | 名词或形容词 | `PoseService`, `CrudRepository` |
| 实现类 (PascalCase) | 接口名 + `Impl` | `PoseServiceImpl` |
| 方法名 (camelCase) | 动词短语，描述操作 | `getPoseById`, `createPose` |
| 变量名 (camelCase) | 名词，描述数据 | `poseId`, `poseList` |
| 常量 (UPPER_SNAKE_CASE) | 全大写，下划线分隔 | `MAX_RETRY_COUNT` |
| 枚举值 (UPPER_SNAKE_CASE) | 全大写，下划线分隔 | `FAT_LOSS`, `MUSCLE_GAIN` |
| DTO 类 (PascalCase) | 用途 + `Request` / `Response` | `PoseRequest`, `PoseResponse` |
| Entity 类 (PascalCase) | 表名对应，可加 `Entity` 后缀 | `PoseEntity` |

---

## 4. 控制器层规范 (Controller)

### 4.1 控制器标准模板

```java
package com.smartpose.pose.controller;

import com.smartpose.pose.model.dto.PoseRequest;
import com.smartpose.pose.model.dto.PoseResponse;
import com.smartpose.pose.service.PoseService;
import io.swagger.v3.oas.annotations.Operation;
import io.swagger.v3.oas.annotations.tags.Tag;
import jakarta.validation.Valid;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.Pageable;
import org.springframework.data.web.PageableDefault;
import org.springframework.http.HttpStatus;
import org.springframework.http.ResponseEntity;
import org.springframework.security.access.prepost.PreAuthorize;
import org.springframework.web.bind.annotation.*;

import java.util.UUID;

/**
 * 姿势管理控制器
 */
@Slf4j
@RestController
@RequestMapping("/api/v1/poses")
@RequiredArgsConstructor
@Tag(name = "姿势管理", description = "姿势库的 CRUD 操作")
public class PoseController {

    private final PoseService poseService;

    /**
     * 根据 ID 获取姿势详情
     */
    @GetMapping("/{id}")
    @Operation(summary = "获取姿势详情", description = "根据姿势 ID 获取完整姿势信息")
    public ResponseEntity<PoseResponse> getPoseById(@PathVariable UUID id) {
        log.debug("Fetching pose with id: {}", id);
        PoseResponse response = poseService.getPoseById(id);
        return ResponseEntity.ok(response);
    }

    /**
     * 分页查询姿势列表
     */
    @GetMapping
    @Operation(summary = "查询姿势列表", description = "支持分页、过滤、排序")
    public ResponseEntity<Page<PoseResponse>> listPoses(
            @RequestParam(required = false) String type,
            @RequestParam(required = false) Integer difficulty,
            @RequestParam(required = false) String keyword,
            @PageableDefault(size = 20, sort = "createdAt") Pageable pageable) {
        log.debug("Listing poses with filters: type={}, difficulty={}, keyword={}",
                type, difficulty, keyword);
        Page<PoseResponse> page = poseService.listPoses(type, difficulty, keyword, pageable);
        return ResponseEntity.ok(page);
    }

    /**
     * 创建姿势 (草稿) — 仅创作者/管理员
     */
    @PostMapping
    @PreAuthorize("hasRole('CREATOR') or hasRole('ADMIN')")
    @ResponseStatus(HttpStatus.CREATED)
    @Operation(summary = "创建姿势", description = "创建新的姿势草稿，需要创作者权限")
    public ResponseEntity<PoseResponse> createPose(@Valid @RequestBody PoseRequest request) {
        log.info("Creating new pose: {}", request.getName());
        PoseResponse response = poseService.createPose(request);
        return ResponseEntity.status(HttpStatus.CREATED).body(response);
    }

    /**
     * 更新姿势
     */
    @PutMapping("/{id}")
    @PreAuthorize("hasRole('CREATOR') or hasRole('ADMIN')")
    @Operation(summary = "更新姿势", description = "更新已有姿势的内容")
    public ResponseEntity<PoseResponse> updatePose(
            @PathVariable UUID id,
            @Valid @RequestBody PoseRequest request) {
        log.info("Updating pose: {}", id);
        PoseResponse response = poseService.updatePose(id, request);
        return ResponseEntity.ok(response);
    }

    /**
     * 删除姿势
     */
    @DeleteMapping("/{id}")
    @PreAuthorize("hasRole('ADMIN')")
    @ResponseStatus(HttpStatus.NO_CONTENT)
    @Operation(summary = "删除姿势", description = "永久删除姿势，仅管理员操作")
    public ResponseEntity<Void> deletePose(@PathVariable UUID id) {
        log.info("Deleting pose: {}", id);
        poseService.deletePose(id);
        return ResponseEntity.noContent().build();
    }
}
```

### 4.2 控制器规范要点

| 规范项 | 要求 | 示例 |
|--------|------|------|
| **注解** | 使用 `@RestController` + `@RequestMapping` | `@RestController @RequestMapping("/api/v1/poses")` |
| **依赖注入** | 使用 `@RequiredArgsConstructor` (构造器注入) | 如 4.1 所示 |
| **日志** | 使用 `@Slf4j` + Lombok | `@Slf4j` |
| **参数验证** | 使用 `@Valid` + Jakarta Validation | `@Valid @RequestBody PoseRequest` |
| **权限控制** | 使用 `@PreAuthorize` | `@PreAuthorize("hasRole('CREATOR')")` |
| **API 文档** | 使用 `@Operation` (SpringDoc) | `@Operation(summary = "...")` |
| **HTTP 状态** | 使用 `ResponseEntity` 或 `@ResponseStatus` | `ResponseEntity.status(HttpStatus.CREATED)` |
| **分页** | 使用 Spring Data `Pageable` | `@PageableDefault(size = 20) Pageable` |

---

## 5. 服务层规范 (Service)

### 5.1 服务接口定义

```java
package com.smartpose.pose.service;

import com.smartpose.pose.model.dto.PoseRequest;
import com.smartpose.pose.model.dto.PoseResponse;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.Pageable;
import java.util.UUID;

/**
 * 姿势服务接口
 */
public interface PoseService {

    /**
     * 根据 ID 获取姿势
     */
    PoseResponse getPoseById(UUID id);

    /**
     * 分页查询姿势列表
     */
    Page<PoseResponse> listPoses(String type, Integer difficulty, String keyword, Pageable pageable);

    /**
     * 创建姿势
     */
    PoseResponse createPose(PoseRequest request);

    /**
     * 更新姿势
     */
    PoseResponse updatePose(UUID id, PoseRequest request);

    /**
     * 删除姿势
     */
    void deletePose(UUID id);
}
```

### 5.2 服务实现类

```java
package com.smartpose.pose.service.impl;

import com.smartpose.pose.exception.BusinessException;
import com.smartpose.pose.exception.ErrorCode;
import com.smartpose.pose.model.dto.PoseRequest;
import com.smartpose.pose.model.dto.PoseResponse;
import com.smartpose.pose.model.entity.PoseEntity;
import com.smartpose.pose.model.mapper.PoseMapper;
import com.smartpose.pose.repository.PoseRepository;
import com.smartpose.pose.service.PoseService;
import lombok.RequiredArgsConstructor;
import lombok.extern.slf4j.Slf4j;
import org.springframework.cache.annotation.CacheEvict;
import org.springframework.cache.annotation.Cacheable;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.Pageable;
import org.springframework.stereotype.Service;
import org.springframework.transaction.annotation.Transactional;

import java.util.UUID;

/**
 * 姿势服务实现
 */
@Slf4j
@Service
@RequiredArgsConstructor
@Transactional(readOnly = true)
public class PoseServiceImpl implements PoseService {

    private final PoseRepository poseRepository;
    private final PoseMapper poseMapper;

    @Override
    @Cacheable(value = "poses", key = "#id")
    public PoseResponse getPoseById(UUID id) {
        log.debug("Fetching pose from database: {}", id);
        PoseEntity entity = poseRepository.findById(id)
                .orElseThrow(() -> new BusinessException(ErrorCode.RESOURCE_NOT_FOUND,
                        "Pose not found: " + id));
        return poseMapper.toResponse(entity);
    }

    @Override
    public Page<PoseResponse> listPoses(String type, Integer difficulty, String keyword, Pageable pageable) {
        // 实现分页查询逻辑
        Page<PoseEntity> entityPage = poseRepository.findByFilters(type, difficulty, keyword, pageable);
        return entityPage.map(poseMapper::toResponse);
    }

    @Override
    @Transactional
    @CacheEvict(value = "poses", allEntries = true)
    public PoseResponse createPose(PoseRequest request) {
        log.info("Creating new pose: {}", request.getName());

        // 检查名称是否重复
        if (poseRepository.existsByName(request.getName())) {
            throw new BusinessException(ErrorCode.RESOURCE_CONFLICT,
                    "Pose name already exists: " + request.getName());
        }

        PoseEntity entity = poseMapper.toEntity(request);
        entity.setStatus(PoseStatus.DRAFT);
        entity = poseRepository.save(entity);

        log.info("Created pose with id: {}", entity.getId());
        return poseMapper.toResponse(entity);
    }

    @Override
    @Transactional
    @CacheEvict(value = "poses", key = "#id")
    public PoseResponse updatePose(UUID id, PoseRequest request) {
        log.info("Updating pose: {}", id);

        PoseEntity entity = poseRepository.findById(id)
                .orElseThrow(() -> new BusinessException(ErrorCode.RESOURCE_NOT_FOUND,
                        "Pose not found: " + id));

        poseMapper.updateEntity(entity, request);
        entity = poseRepository.save(entity);

        log.info("Updated pose: {}", id);
        return poseMapper.toResponse(entity);
    }

    @Override
    @Transactional
    @CacheEvict(value = "poses", key = "#id")
    public void deletePose(UUID id) {
        log.info("Deleting pose: {}", id);

        if (!poseRepository.existsById(id)) {
            throw new BusinessException(ErrorCode.RESOURCE_NOT_FOUND,
                    "Pose not found: " + id);
        }

        poseRepository.deleteById(id);
        log.info("Deleted pose: {}", id);
    }
}
```

### 5.3 服务层规范要点

| 规范项 | 要求 | 示例 |
|--------|------|------|
| **事务** | 读操作 `@Transactional(readOnly = true)`，写操作 `@Transactional` | 如 5.2 所示 |
| **缓存** | 高频查询使用 `@Cacheable`，写操作使用 `@CacheEvict` | `@Cacheable(value = "poses", key = "#id")` |
| **异常** | 使用自定义业务异常，统一错误码 | `new BusinessException(ErrorCode.RESOURCE_NOT_FOUND, "...")` |
| **日志** | INFO 记录业务变更，DEBUG 记录查询 | 如 5.2 所示 |
| **实体转换** | 使用 MapStruct / 手动转换 | `poseMapper.toResponse(entity)` |

---

## 6. 数据访问层规范 (Repository)

```java
package com.smartpose.pose.repository;

import com.smartpose.pose.model.entity.PoseEntity;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.Pageable;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;
import org.springframework.stereotype.Repository;

import java.util.Optional;
import java.util.UUID;

/**
 * 姿势数据访问层
 */
@Repository
public interface PoseRepository extends JpaRepository<PoseEntity, UUID> {

    /**
     * 根据名称检查是否存在
     */
    boolean existsByName(String name);

    /**
     * 根据 ID 和状态查询
     */
    Optional<PoseEntity> findByIdAndStatus(UUID id, PoseStatus status);

    /**
     * 根据类型查询
     */
    Page<PoseEntity> findByType(String type, Pageable pageable);

    /**
     * 多条件分页查询
     */
    @Query("SELECT p FROM PoseEntity p WHERE " +
            "(:type IS NULL OR p.type = :type) AND " +
            "(:difficulty IS NULL OR p.difficulty = :difficulty) AND " +
            "(:keyword IS NULL OR p.name LIKE %:keyword% OR p.tags LIKE %:keyword%)")
    Page<PoseEntity> findByFilters(
            @Param("type") String type,
            @Param("difficulty") Integer difficulty,
            @Param("keyword") String keyword,
            Pageable pageable);
}
```

---

## 7. 配置类规范

```java
package com.smartpose.pose.config;

import org.springframework.cache.CacheManager;
import org.springframework.cache.annotation.EnableCaching;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.data.redis.cache.RedisCacheConfiguration;
import org.springframework.data.redis.cache.RedisCacheManager;
import org.springframework.data.redis.connection.RedisConnectionFactory;
import org.springframework.data.redis.serializer.GenericJackson2JsonRedisSerializer;
import org.springframework.data.redis.serializer.RedisSerializationContext;
import org.springframework.data.redis.serializer.StringRedisSerializer;

import java.time.Duration;

/**
 * Redis 缓存配置
 */
@Configuration
@EnableCaching
public class RedisConfig {

    @Bean
    public CacheManager cacheManager(RedisConnectionFactory connectionFactory) {
        RedisCacheConfiguration config = RedisCacheConfiguration.defaultCacheConfig()
                .entryTtl(Duration.ofHours(1))
                .serializeKeysWith(
                        RedisSerializationContext.SerializationPair.fromSerializer(new StringRedisSerializer()))
                .serializeValuesWith(
                        RedisSerializationContext.SerializationPair.fromSerializer(
                                new GenericJackson2JsonRedisSerializer()))
                .disableCachingNullValues();

        return RedisCacheManager.builder(connectionFactory)
                .cacheDefaults(config)
                .build();
    }
}
```

---

## 8. 异常处理规范

### 8.1 全局异常处理器

```java
package com.smartpose.pose.exception;

import lombok.extern.slf4j.Slf4j;
import org.springframework.http.HttpStatus;
import org.springframework.http.ResponseEntity;
import org.springframework.validation.FieldError;
import org.springframework.web.bind.MethodArgumentNotValidException;
import org.springframework.web.bind.annotation.ExceptionHandler;
import org.springframework.web.bind.annotation.RestControllerAdvice;

import java.util.HashMap;
import java.util.Map;

@Slf4j
@RestControllerAdvice
public class GlobalExceptionHandler {

    /**
     * 业务异常处理
     */
    @ExceptionHandler(BusinessException.class)
    public ResponseEntity<ErrorResponse> handleBusinessException(BusinessException ex) {
        log.warn("Business exception: {}", ex.getMessage(), ex);
        ErrorResponse response = ErrorResponse.builder()
                .code(ex.getErrorCode().getCode())
                .message(ex.getMessage())
                .errorType(ex.getErrorCode().name())
                .timestamp(System.currentTimeMillis())
                .build();
        return ResponseEntity.status(ex.getErrorCode().getHttpStatus()).body(response);
    }

    /**
     * 参数校验异常处理
     */
    @ExceptionHandler(MethodArgumentNotValidException.class)
    public ResponseEntity<ErrorResponse> handleValidationException(MethodArgumentNotValidException ex) {
        Map<String, String> errors = new HashMap<>();
        ex.getBindingResult().getAllErrors().forEach(error -> {
            String fieldName = ((FieldError) error).getField();
            String errorMessage = error.getDefaultMessage();
            errors.put(fieldName, errorMessage);
        });

        ErrorResponse response = ErrorResponse.builder()
                .code(3001)
                .message("Validation failed")
                .errorType("VALIDATION_ERROR")
                .details(errors)
                .timestamp(System.currentTimeMillis())
                .build();
        return ResponseEntity.status(HttpStatus.BAD_REQUEST).body(response);
    }
}
```

### 8.2 错误码枚举

```java
package com.smartpose.pose.exception;

import org.springframework.http.HttpStatus;

public enum ErrorCode {
    // 系统错误 (1xxx)
    INTERNAL_ERROR(1000, HttpStatus.INTERNAL_SERVER_ERROR),
    SERVICE_UNAVAILABLE(1001, HttpStatus.SERVICE_UNAVAILABLE),

    // 认证错误 (2xxx)
    INVALID_TOKEN(2001, HttpStatus.UNAUTHORIZED),
    TOKEN_EXPIRED(2002, HttpStatus.UNAUTHORIZED),
    INSUFFICIENT_PERMISSION(2004, HttpStatus.FORBIDDEN),

    // 请求错误 (3xxx)
    VALIDATION_ERROR(3001, HttpStatus.BAD_REQUEST),
    MISSING_FIELD(3003, HttpStatus.BAD_REQUEST),

    // 资源错误 (4xxx)
    RESOURCE_NOT_FOUND(4001, HttpStatus.NOT_FOUND),
    RESOURCE_CONFLICT(4002, HttpStatus.CONFLICT),

    // 业务错误 (5xxx)
    POSE_NOT_OFFLINE_COMPATIBLE(5001, HttpStatus.BAD_REQUEST),
    OFFLINE_PACKAGE_DOWNLOAD_FAILED(5002, HttpStatus.INTERNAL_SERVER_ERROR);

    private final int code;
    private final HttpStatus httpStatus;

    ErrorCode(int code, HttpStatus httpStatus) {
        this.code = code;
        this.httpStatus = httpStatus;
    }

    public int getCode() { return code; }
    public HttpStatus getHttpStatus() { return httpStatus; }
}
```

---

## 9. 测试规范

```java
package com.smartpose.pose.service.impl;

import com.smartpose.pose.model.dto.PoseRequest;
import com.smartpose.pose.model.dto.PoseResponse;
import com.smartpose.pose.model.entity.PoseEntity;
import com.smartpose.pose.repository.PoseRepository;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.ExtendWith;
import org.mockito.InjectMocks;
import org.mockito.Mock;
import org.mockito.junit.jupiter.MockitoExtension;

import java.util.Optional;
import java.util.UUID;

import static org.assertj.core.api.Assertions.assertThat;
import static org.assertj.core.api.Assertions.assertThatThrownBy;
import static org.mockito.ArgumentMatchers.any;
import static org.mockito.Mockito.when;

@ExtendWith(MockitoExtension.class)
class PoseServiceImplTest {

    @Mock
    private PoseRepository poseRepository;

    @Mock
    private PoseMapper poseMapper;

    @InjectMocks
    private PoseServiceImpl poseService;

    @Test
    void getPoseById_shouldReturnPose_whenExists() {
        // Given
        UUID id = UUID.randomUUID();
        PoseEntity entity = new PoseEntity();
        PoseResponse expectedResponse = new PoseResponse();

        when(poseRepository.findById(id)).thenReturn(Optional.of(entity));
        when(poseMapper.toResponse(entity)).thenReturn(expectedResponse);

        // When
        PoseResponse response = poseService.getPoseById(id);

        // Then
        assertThat(response).isEqualTo(expectedResponse);
    }

    @Test
    void getPoseById_shouldThrowException_whenNotFound() {
        // Given
        UUID id = UUID.randomUUID();
        when(poseRepository.findById(id)).thenReturn(Optional.empty());

        // When & Then
        assertThatThrownBy(() -> poseService.getPoseById(id))
                .isInstanceOf(BusinessException.class)
                .hasMessageContaining("Pose not found");
    }
}
```

---

## 10. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose Java Spring 后端编码风格的核心规范，微服务架构请参考 [Cloud-Backend-Microservices](./Cloud-Backend-Microservices.md) Section 2（微服务详细设计），技术栈选型请参考 [Cloud-Backend-Stack-Selection](./Cloud-Backend-Stack-Selection.md) Section 3（最终选型决策），JVM 调优请参考 [Memory-And-GC-Tuning](../04-OPER/Memory-And-GC-Tuning.md) Section 3.1（JVM堆内存配置）。*