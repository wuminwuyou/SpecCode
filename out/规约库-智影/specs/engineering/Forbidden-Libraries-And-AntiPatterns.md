# SmartPose - 工程规范：禁用库与反模式

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Package-Structure-And-Dependencies](./Package-Structure-And-Dependencies.md) — Section 3 (依赖管理), Section 5 (依赖规则与约束)
- [Dependency-Inversion-and-Rules](./Dependency-Inversion-and-Rules.md) — Section 3 (分层依赖规则), Section 4 (接口设计规范)
- [Local-Storage-Cache-Architecture](./Local-Storage-Cache-Architecture.md) — Section 2 (存储分层架构), Section 3 (存储模块详细设计)
- [Privacy-OnDevice-Camera-Policy](../05-QUAL/Privacy-OnDevice-Camera-Policy.md) — Section 3.1 (本地数据处理原则)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 项目中禁止使用的第三方库、技术方案和编码反模式，确保：
- 代码库安全、可维护、可扩展
- 避免已知有问题的库和模式
- 团队编码规范统一，减少技术债务
- 隐私和安全合规要求得到满足

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **安全优先** | 禁用有已知安全漏洞或隐私风险的库 |
| **维护性优先** | 禁用已停止维护或社区活跃度低的库 |
| **性能优先** | 禁用会导致性能问题的模式 |
| **可测试性优先** | 禁用会导致代码难以测试的模式 |

---

## 2. 禁用库清单

### 2.1 React Native / 移动端禁用库

| 库名 | 版本 | 禁用原因 | 替代方案 |
|------|------|----------|----------|
| **react-native-async-storage** | 所有版本 | 性能低下，仅支持字符串存储，不适合频繁读写 | `react-native-mmkv` |
| **react-native-sqlite-2** | 所有版本 | 已停止维护，社区不活跃 | `react-native-sqlite-storage` |
| **react-native-camera** | 所有版本 | 已废弃，不再维护 | `react-native-camera-kit` |
| **react-native-video** | < 6.0 | 旧版本性能问题 | `react-native-video` >= 6.0 |
| **react-native-vector-icons** | 使用前需评估 | 包体积大，影响启动速度 | `react-native-svg` + 自定义图标 |
| **lodash** | 所有版本 | 包体积大，仅需少数方法 | `lodash-es` 按需导入 |
| **moment.js** | 所有版本 | 包体积大，API 设计过时 | `dayjs` 或 `date-fns` |
| **realm** | 所有版本 | 包体积过大，增加 APK 大小 | SQLite + MMKV |
| **redux-persist** | 所有版本 | 与 MMKV 配合不佳，性能问题 | MMKV 原生持久化 |
| **react-native-fbsdk** | 所有版本 | 第三方登录非必需，隐私合规风险 | 使用 OAuth 2.0 原生实现 |

### 2.2 Android 原生禁用库

| 库名 | 禁用原因 | 替代方案 |
|------|----------|----------|
| **org.json:json** (Android 内置) | 性能低下，API 繁琐 | `Gson` 或 `Jackson` |
| **android.support:*** | 已废弃，不再维护 | `androidx.*` 系列 |
| **com.google.android.gms:play-services-*** (完整包) | 包体积过大，按需使用 | 仅引入所需模块 |
| **org.apache.http.legacy** | 已废弃，安全风险 | `OkHttp` |
| **Jack 编译器** | 已废弃 | D8 + R8 |

### 2.3 iOS 原生禁用库

| 库名 | 禁用原因 | 替代方案 |
|------|----------|----------|
| **AFNetworking** | 已停止维护 | `Alamofire` 或 `URLSession` |
| **MBProgressHUD** | 已过时，API 设计不符合现代标准 | 自定义 Toast/HUD 组件 |
| **SDWebImage** (< 5.0) | 旧版本性能问题 | `SDWebImage` >= 5.0 |
| **Realm (iOS)** | 包体积过大 | SQLite + Core Data |
| **CocoaLumberjack** (仅需基础日志时) | 过度设计，增加复杂度 | `os_log` 或自定义日志 |

### 2.4 云端后端禁用库

| 库名 | 禁用原因 | 替代方案 |
|------|----------|----------|
| **javax.xml.bind** | Java 9+ 已移除 | `jakarta.xml.bind` |
| **commons-logging** | 日志门面冲突 | `slf4j` + `logback` |
| **log4j 1.x** | 已停止维护，安全漏洞 | `log4j2` 或 `logback` |
| **commons-httpclient** | 已停止维护 | `Apache HttpClient 5` 或 `OkHttp` |
| **jedis** (< 4.0) | 旧版本性能问题 | `jedis` >= 4.0 或 `lettuce` |
| **hibernate-validator** (< 6.0) | 旧版本不支持 Jakarta EE | `hibernate-validator` >= 6.0 |
| **org.springframework:spring-orm** (仅 Hibernate 4) | Hibernate 4 已停止维护 | Hibernate 6 + Spring Boot 3 |

### 2.5 禁用库的快速识别

| 禁用原因分类 | 说明 | 示例库 |
|-------------|------|--------|
| **安全漏洞** | 已知 CVE，存在安全风险 | log4j 1.x, Apache Commons FileUpload 旧版 |
| **停止维护** | 超过 2 年无更新 | react-native-camera, AFNetworking |
| **性能问题** | 影响应用启动速度或运行时性能 | react-native-async-storage, moment.js |
| **包体积过大** | 增加 APK/IPA 体积 | realm, 完整 Google Play Services |
| **隐私合规** | 未经用户同意收集数据 | 部分第三方 SDK |

---

## 3. 反模式清单

### 3.1 架构反模式

| 反模式 | 描述 | 示例 | 正确做法 |
|--------|------|------|----------|
| **循环依赖** | 模块间形成依赖环 | `A → B → A` | 引入接口或中间层解耦 |
| **大泥球** | 单模块承担过多职责 | 一个 Service 包含 5000+ 行代码 | 按职责拆分多个 Service |
| **硬编码依赖** | 直接使用具体实现而非接口 | `new PoseRepositoryImpl()` | 依赖注入接口 |
| **God Object** | 单个对象管理全局状态 | 一个类包含 100+ 方法 | 按单一职责拆分 |
| **服务定位器滥用** | 到处使用 ServiceLocator | 每个类都调用 `ServiceLocator.get()` | 构造函数注入 |

### 3.2 代码反模式

| 反模式 | 描述 | 示例 | 正确做法 |
|--------|------|------|----------|
| **魔法数字/字符串** | 硬编码常量值 | `if (status == 3)` | 使用枚举或常量类 |
| **长方法** | 方法超过 50 行 | 一个方法做多件事情 | 拆分为多个小方法 |
| **重复代码** | 相同逻辑出现在多处 | 多处复制粘贴 | 提取公共方法/工具类 |
| **过早优化** | 在不必要的地方优化 | 微优化导致可读性下降 | 先保证可读性，再按需优化 |
| **空值返回** | 方法返回 null 导致 NPE | `return null` | 使用 `Optional` 或空对象模式 |

### 3.3 移动端反模式

| 反模式 | 描述 | 示例 | 正确做法 |
|--------|------|------|----------|
| **在 UI 线程做耗时操作** | 在主线程执行网络/IO | 在 `useEffect` 中直接 `fetch` | 使用 `useEffect` + 异步函数 |
| **内存泄漏** | 未清理事件监听器/定时器 | `addListener` 未在 `useEffect` 清理 | 在清理函数中移除监听 |
| **过度重渲染** | 不必要的组件更新 | 每次父组件更新都重渲染 | 使用 `React.memo` + `useMemo` + `useCallback` |
| **忽略平台差异** | 不考虑 iOS/Android 差异 | 所有平台使用相同样式 | 使用 `Platform.select` 适配 |
| **直接修改状态** | 修改状态而不通过 setState | `state.value = 123` | 使用 `setState` 或 Store 的 Action |

### 3.4 云端反模式

| 反模式 | 描述 | 示例 | 正确做法 |
|--------|------|------|----------|
| **N+1 查询** | 循环中逐条查询数据库 | `for (id: ids) { repo.findById(id) }` | 使用批量查询 `repo.findAllById(ids)` |
| **大事务** | 事务中包含耗时操作或外部调用 | `@Transactional` 中包含 HTTP 调用 | 拆分事务，外部调用在事务外 |
| **SELECT \*** | 查询所有列但只使用部分 | `SELECT * FROM poses` | 只查询需要的列 |
| **使用裸 SQL 拼接** | 字符串拼接 SQL 语句 | `"WHERE name = '" + name + "'"` | 使用参数化查询 (JPA/MyBatis) |
| **滥用 `@Async`** | 不考虑后果的异步化 | 所有方法都加 `@Async` | 仅对必要的耗时操作使用 |

---

## 4. 具体反模式示例与解决方案

### 4.1 循环依赖

```java
// ❌ 错误：循环依赖
@Service
public class PoseService {
    private final UserService userService;  // PoseService 依赖 UserService
    // ...
}

@Service
public class UserService {
    private final PoseService poseService;  // UserService 依赖 PoseService
    // 启动失败: BeanCurrentlyInCreationException
}
```

```java
// ✅ 正确：引入接口或使用 @Lazy
@Service
public class PoseService {
    private final UserService userService;
    
    public PoseService(@Lazy UserService userService) {
        this.userService = userService;
    }
}
// 或：提取公共逻辑到第三个服务
@Service
public class CommonService {
    // 被 PoseService 和 UserService 共同依赖
}
```

### 4.2 N+1 查询 (JPA)

```java
// ❌ 错误：N+1 查询
@Transactional
public List<PoseResponse> getPosesWithCreator() {
    List<PoseEntity> poses = poseRepository.findAll();
    for (PoseEntity pose : poses) {
        // 每次循环都查询一次 creator (N+1)
        pose.setCreator(userRepository.findById(pose.getCreatorId()));
    }
    return poses.stream().map(this::toResponse).collect(Collectors.toList());
}
```

```java
// ✅ 正确：使用 JOIN FETCH 或批量查询
@Query("SELECT p FROM PoseEntity p JOIN FETCH p.creator")
List<PoseEntity> findAllWithCreator();

// 或使用批量查询
public List<PoseResponse> getPosesWithCreator() {
    List<PoseEntity> poses = poseRepository.findAll();
    Set<UUID> creatorIds = poses.stream()
        .map(PoseEntity::getCreatorId)
        .collect(Collectors.toSet());
    Map<UUID, UserEntity> creatorMap = userRepository.findAllById(creatorIds)
        .stream()
        .collect(Collectors.toMap(UserEntity::getId, Function.identity()));
    
    // 填充 creator
    poses.forEach(pose -> 
        pose.setCreator(creatorMap.get(pose.getCreatorId())));
    return poses.stream().map(this::toResponse).collect(Collectors.toList());
}
```

### 4.3 内存泄漏 (React Native)

```typescript
// ❌ 错误：未清理监听器
useEffect(() => {
  const subscription = eventEmitter.addListener('event', handleEvent);
  // 没有清理 → 内存泄漏
}, []);

// ✅ 正确：在清理函数中移除
useEffect(() => {
  const subscription = eventEmitter.addListener('event', handleEvent);
  return () => {
    subscription.remove();  // 清理
  };
}, []);
```

### 4.4 硬编码依赖

```typescript
// ❌ 错误：硬编码依赖
export class TrainingUseCase {
  execute() {
    const repository = new PoseRepositoryImpl();  // 硬编码具体实现
    // 难以测试，无法 Mock
  }
}

// ✅ 正确：依赖注入
export class TrainingUseCase {
  constructor(private repository: IPoseRepository) {}
  
  execute() {
    // 使用注入的 repository
  }
}
```

---

## 5. 自动检测与质量门禁

### 5.1 检测工具配置

| 检测项 | 工具 | 配置建议 |
|--------|------|----------|
| 循环依赖 | ESLint (`import/no-cycle`) | 错误级别 |
| 未使用的依赖 | ESLint (`import/no-unused-modules`) | 警告级别 |
| 安全漏洞 (后端) | OWASP Dependency Check | 阻断级别 (高危漏洞) |
| 安全漏洞 (移动端) | npm audit / Snyk | 阻断级别 (高危漏洞) |
| 代码复杂度 | SonarQube | 圈复杂度 > 10 警告 |
| 重复代码 | SonarQube | 重复率 > 5% 警告 |
| 大文件 | SonarQube | 文件 > 500 行警告 |

### 5.2 CI/CD 质量门禁

```yaml
# .gitlab-ci.yml (部分示例)
quality-check:
  stage: test
  script:
    # 依赖安全检查
    - npm audit --production --audit-level=high
    # ESLint 检查 (含循环依赖检测)
    - npm run lint
    # 类型检查
    - npm run type-check
    # SonarQube 分析
    - sonar-scanner
  only:
    - merge_requests
  allow_failure: false  # 必须通过
```

---

## 6. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 禁用库与反模式的核心规范，包结构与依赖规则请参考 [Package-Structure-And-Dependencies](./Package-Structure-And-Dependencies.md) Section 5（依赖规则与约束），依赖倒置原则请参考 [Dependency-Inversion-and-Rules](./Dependency-Inversion-and-Rules.md) Section 3（分层依赖规则），本地存储选型请参考 [Local-Storage-Cache-Architecture](./Local-Storage-Cache-Architecture.md) Section 2（存储分层架构）。*