# SmartPose - 架构设计：依赖倒置与分层规则

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Package-Structure-And-Dependencies](./Package-Structure-And-Dependencies.md) — Section 2 (包组织结构), Section 5 (依赖规则与约束)
- [Integration-And-Contract-Testing](../05-QUAL/Integration-And-Contract-Testing.md) — Section 3.1 (服务契约测试), Section 4.2 (Mock依赖测试)
- [Mobile-App-Layer-Architecture](./Mobile-App-Layer-Architecture.md) — Section 2.3 (领域层), Section 2.4 (基础设施层), Section 8 (依赖关系总结)
- [Forbidden-Libraries-And-AntiPatterns](../03-ENGR/Forbidden-Libraries-And-AntiPatterns.md) — Section 4.1 (循环依赖反模式), Section 4.2 (硬编码依赖反模式)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 移动应用的依赖倒置原则（Dependency Inversion Principle）、分层依赖规则、依赖注入规范和模块边界约束，确保：
- 高层模块不依赖低层模块，两者都依赖抽象
- 抽象不依赖具体实现，具体实现依赖抽象
- 模块间耦合度最小化，可测试性最大化
- 代码变更影响范围可控

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **依赖倒置 (DIP)** | 上层定义接口，下层实现接口，依赖方向指向抽象 |
| **单向依赖** | 依赖方向始终从表现层 → 应用层 → 领域层 ← 基础设施层 |
| **接口隔离 (ISP)** | 接口应小而专注，避免臃肿的"上帝接口" |
| **显式依赖** | 依赖通过构造函数或方法参数显式传递，不使用隐式全局状态 |
| **可测试性优先** | 所有依赖可被 Mock/Stub 替换，支持单元测试 |

---

## 2. 依赖倒置原则 (DIP) 架构

### 2.1 传统三层架构 vs 依赖倒置架构

```
【传统三层架构 - 依赖方向向下】
┌─────────────────────────────────────────────────────────────────┐
│  表现层 (UI)                                                   │
│      ↓ 直接依赖                                                 │
│  业务逻辑层 (Business Logic)                                   │
│      ↓ 直接依赖                                                 │
│  数据访问层 (Data Access)                                      │
└─────────────────────────────────────────────────────────────────┘

【依赖倒置架构 - 依赖方向指向抽象】
┌─────────────────────────────────────────────────────────────────┐
│  表现层 (UI) ─────────────────────────────────────────────┐    │
│      ↓ 依赖 (接口)                                       │    │
│  应用层 (Application) ───────▶ 领域层接口 (Domain Interfaces) │    │
│      ↓ 依赖 (接口)                                       │    │
│  领域层 (Domain) ◀───────────────────────────────────────┘    │
│      ↑ 实现 (接口)                                            │
│  基础设施层 (Infrastructure)                                   │
│      ↑ 实现 (接口)                                            │
│  外部依赖 (第三方库/原生平台)                                  │
└─────────────────────────────────────────────────────────────────┘
```

### 2.2 SmartPose 依赖倒置架构

```
┌─────────────────────────────────────────────────────────────────────────────────┐
│                          表现层 (Presentation)                                   │
│  ┌──────────────────────────────────────────────────────────────────────────┐   │
│  │  Pages / Components                                                    │   │
│  │  依赖 → 应用层服务接口 (通过 ServiceLocator 获取)                       │   │
│  └──────────────────────────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────────────────────────┘
                                          │
                                          ▼ 依赖 (抽象接口)
┌─────────────────────────────────────────────────────────────────────────────────┐
│                          应用层 (Application)                                   │
│  ┌──────────────────────────────────────────────────────────────────────────┐   │
│  │  UseCases / Stores                                                    │   │
│  │  依赖 → 领域层仓储接口 (IPoseRepository, ITrainingRecordRepository)     │   │
│  │  依赖 → 领域层服务接口 (IAIEngineService, ICameraService)              │   │
│  └──────────────────────────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────────────────────────┘
                                          │
                                          ▼ 依赖 (抽象接口)
┌─────────────────────────────────────────────────────────────────────────────────┐
│                          领域层 (Domain)                                        │
│  ┌──────────────────────────────────────────────────────────────────────────┐   │
│  │  Models (实体)                                                         │   │
│  │  Repository Interfaces (抽象)                                          │   │
│  │  Service Interfaces (抽象)                                            │   │
│  │  ⚠️ 领域层不依赖任何其他层，是纯净的业务模型层                          │   │
│  └──────────────────────────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────────────────────────┘
                                          ▲
                                          │ 实现 (具体实现)
┌─────────────────────────────────────────────────────────────────────────────────┐
│                        基础设施层 (Infrastructure)                               │
│  ┌──────────────────────────────────────────────────────────────────────────┐   │
│  │  Repository Implementations (PoseRepositoryImpl, ...)                  │   │
│  │  Service Implementations (AIEngineServiceImpl, CameraServiceImpl)      │   │
│  │  DataSources (SQLite, MMKV, API Client)                               │   │
│  │  Bridges (Camera Bridge, AI Engine Bridge)                            │   │
│  └──────────────────────────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────────────────────────┘
                                          ▲
                                          │ 实现 (原生/第三方)
┌─────────────────────────────────────────────────────────────────────────────────┐
│                        外部依赖层 (External)                                    │
│  ┌──────────────────────────────────────────────────────────────────────────┐   │
│  │  React Native 框架  │  TFLite 引擎  │  原生模块  │  第三方 SDK          │   │
│  └──────────────────────────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────────────────────────┘
```

---

## 3. 分层依赖规则

### 3.1 依赖规则矩阵

| 源层级 | 目标层级 | 是否允许 | 依赖方式 | 示例 |
|--------|----------|----------|----------|------|
| 表现层 | 应用层 | ✅ 允许 | 通过服务门面 (Service Facade) | `TrainingService.startTraining()` |
| 表现层 | 领域层 (接口) | ✅ 允许 | 直接依赖接口 | `IPoseRepository` (通过Store) |
| 表现层 | 领域层 (实现) | ❌ 禁止 | 不可直接依赖具体类 | ~~`PoseRepositoryImpl`~~ |
| 表现层 | 基础设施层 | ❌ 禁止 | 不可直接依赖 | ~~`SQLiteDatabase`~~ |
| 应用层 | 领域层 (接口) | ✅ 允许 | 通过构造函数注入 | `constructor(private repo: IPoseRepository)` |
| 应用层 | 领域层 (实现) | ❌ 禁止 | 不可直接依赖具体类 | ~~`new PoseRepositoryImpl()`~~ |
| 应用层 | 基础设施层 | ❌ 禁止 | 不可直接依赖 | ~~`ApiClient.post()`~~ |
| 领域层 | 任何层 | ❌ 禁止 | 领域层纯净无依赖 | — |
| 基础设施层 | 领域层 (接口) | ✅ 允许 | 实现接口 | `class PoseRepositoryImpl implements IPoseRepository` |
| 基础设施层 | 应用层 | ❌ 禁止 | 不可反向依赖 | ~~`import { UseCase } from '@application'`~~ |
| 基础设施层 | 表现层 | ❌ 禁止 | 不可反向依赖 | ~~`import { Page } from '@presentation'`~~ |

### 3.2 依赖关系图

```
┌──────────────┐          ┌──────────────────────────────────────┐
│  表现层      │          │           领域层                     │
│  (Pages)     │─────────▶│  ┌─────────────────────────────┐   │
│              │  依赖     │  │  IAIEngineService           │   │
│              │          │  │  ICameraService             │   │
│              │          │  │  IPoseRepository            │   │
│              │          │  │  ITrainingRecordRepository  │   │
│              │          │  └─────────────────────────────┘   │
└──────────────┘          └──────────────────────────────────────┘
        │                                     ▲
        │ 依赖                                 │ 实现
        ▼                                     │
┌──────────────┐          ┌──────────────────────────────────────┐
│  应用层      │─────────▶│           基础设施层                   │
│  (UseCases)  │  依赖     │  ┌─────────────────────────────┐   │
│              │          │  │  AIEngineServiceImpl         │   │
│              │          │  │  CameraServiceImpl           │   │
│              │          │  │  PoseRepositoryImpl          │   │
│              │          │  │  TrainingRecordRepositoryImpl│   │
│              │          │  └─────────────────────────────┘   │
└──────────────┘          └──────────────────────────────────────┘
        │                                     │
        │ 依赖                                 │ 依赖
        ▼                                     ▼
┌──────────────┐          ┌──────────────────────────────────────┐
│  领域层      │          │           外部依赖                    │
│  (接口)      │          │  ┌─────────────────────────────┐   │
│              │          │  │  react-native-mmkv           │   │
│              │          │  │  react-native-sqlite-storage │   │
│              │          │  │  react-native-tflite        │   │
│              │          │  │  axios                       │   │
│              │          │  └─────────────────────────────┘   │
└──────────────┘          └──────────────────────────────────────┘
```

### 3.3 循环依赖禁止规则

| 禁止模式 | 说明 | 检测方法 |
|----------|------|----------|
| 表现层 ↔ 应用层 | 双向依赖 | ESLint `import/no-cycle` |
| 应用层 ↔ 基础设施层 | 双向依赖 | ESLint `import/no-cycle` |
| 领域层 → 任何层 | 领域层被依赖，不能依赖其他层 | 代码审查 |
| 同层内模块循环依赖 | A 依赖 B，B 依赖 A | ESLint `import/no-cycle` |

---

## 4. 接口设计规范

### 4.1 接口定义位置

所有接口定义在 **领域层 (Domain Layer)**，具体实现在 **基础设施层 (Infrastructure Layer)**。

```typescript
// ✅ 正确：接口定义在 domain/services/interfaces/
// src/domain/services/interfaces/IAIEngineService.ts
export interface IAIEngineService {
  loadModel(modelPath: string, config?: ModelConfig): Promise<void>;
  infer(frame: VideoFrame): Promise<InferenceResult>;
  getInferenceLatency(): number;
  setDelegate(delegateType: 'GPU' | 'CPU' | 'NPU'): Promise<void>;
}

// ✅ 正确：接口定义在 domain/repositories/interfaces/
// src/domain/repositories/interfaces/IPoseRepository.ts
export interface IPoseRepository {
  getPoseById(id: string): Promise<Pose | null>;
  getOfflinePoses(): Promise<Pose[]>;
  savePose(pose: Pose): Promise<void>;
  deletePose(id: string): Promise<void>;
  searchPoses(keyword: string): Promise<Pose[]>;
}

// ❌ 错误：接口定义在基础设施层 (不应该)
// src/infrastructure/services/AIEngineService.ts
export interface IAIEngineService { ... }

// ❌ 错误：接口定义在应用层 (不应该)
// src/application/services/IAIEngineService.ts
export interface IAIEngineService { ... }
```

### 4.2 接口设计原则

| 原则 | 说明 | 示例 |
|------|------|------|
| **单一职责** | 一个接口只负责一类功能 | `IPoseRepository` 只负责姿势数据访问 |
| **接口隔离** | 接口方法应小而专注 | 拆分 `IAIEngineService` 和 `IModelManagerService` |
| **依赖最小化** | 接口参数使用基础类型或领域模型 | 避免使用第三方库类型作为参数 |
| **返回类型明确** | 使用 Promise<T> 明确异步返回类型 | `Promise<Pose | null>` |

### 4.3 接口与实现命名规范

| 类型 | 命名规范 | 示例 |
|------|----------|------|
| 接口 (Repository) | `I{Entity}Repository` | `IPoseRepository` |
| 接口 (Service) | `I{Function}Service` | `IAIEngineService` |
| 实现 (Repository) | `{Entity}RepositoryImpl` | `PoseRepositoryImpl` |
| 实现 (Service) | `{Function}ServiceImpl` | `AIEngineServiceImpl` |
| 抽象基类 | `Base{Name}` | `BaseRepository` |

---

## 5. 依赖注入 (DI) 规范

### 5.1 构造函数注入 (推荐)

所有依赖通过构造函数显式传递，便于测试和替换。

```typescript
// ✅ 正确：构造函数注入
// src/application/usecases/training/StartTrainingUseCase.ts
export class StartTrainingUseCase {
  constructor(
    private readonly poseRepository: IPoseRepository,
    private readonly aiEngineService: IAIEngineService,
    private readonly cameraService: ICameraService,
    private readonly trainingStore: TrainingStore
  ) {}
  
  async execute(poseId: string): Promise<void> {
    const pose = await this.poseRepository.getPoseById(poseId);
    if (!pose) {
      throw new Error(`Pose ${poseId} not found`);
    }
    // ... 业务逻辑
  }
}
```

### 5.2 服务定位器模式 (Service Locator)

用于表现层获取应用层服务，避免深层依赖传递。

```typescript
// src/application/services/ServiceLocator.ts
export class ServiceLocator {
  private static instance: ServiceLocator;
  private readonly services: Map<string, any> = new Map();
  
  static getInstance(): ServiceLocator {
    if (!ServiceLocator.instance) {
      ServiceLocator.instance = new ServiceLocator();
    }
    return ServiceLocator.instance;
  }
  
  register<T>(key: string, instance: T): void {
    this.services.set(key, instance);
  }
  
  get<T>(key: string): T {
    const service = this.services.get(key);
    if (!service) {
      throw new Error(`Service ${key} not registered`);
    }
    return service as T;
  }
}

// 使用示例 (表现层)
// src/presentation/pages/training/TrainingPage.tsx
export const TrainingPage: React.FC = () => {
  const serviceLocator = ServiceLocator.getInstance();
  const trainingService = serviceLocator.get<TrainingService>('TrainingService');
  
  const startTraining = async (poseId: string) => {
    await trainingService.startTraining(poseId);
  };
  // ...
};
```

### 5.3 容器配置与注册

```typescript
// src/infrastructure/di/Container.ts
export class Container {
  private readonly serviceLocator: ServiceLocator;
  
  constructor() {
    this.serviceLocator = ServiceLocator.getInstance();
    this.registerDependencies();
  }
  
  private registerDependencies(): void {
    // 注册仓储实现 (绑定到接口)
    this.serviceLocator.register<IPoseRepository>(
      'IPoseRepository',
      new PoseRepositoryImpl(
        this.serviceLocator.get<SQLiteDatabase>('SQLiteDatabase'),
        this.serviceLocator.get<IFileSystem>('IFileSystem'),
        this.serviceLocator.get<ILRUCache>('PoseCache')
      )
    );
    
    this.serviceLocator.register<ITrainingRecordRepository>(
      'ITrainingRecordRepository',
      new TrainingRecordRepositoryImpl(
        this.serviceLocator.get<SQLiteDatabase>('SQLiteDatabase'),
        this.serviceLocator.get<MMKVInstance>('MMKVInstance')
      )
    );
    
    // 注册服务实现 (绑定到接口)
    this.serviceLocator.register<IAIEngineService>(
      'IAIEngineService',
      new AIEngineServiceImpl(
        this.serviceLocator.get<IAIEngineBridge>('IAIEngineBridge'),
        this.serviceLocator.get<IModelManager>('ModelManager')
      )
    );
    
    this.serviceLocator.register<ICameraService>(
      'ICameraService',
      new CameraServiceImpl(
        this.serviceLocator.get<ICameraBridge>('ICameraBridge')
      )
    );
    
    // 注册应用服务 (门面)
    this.serviceLocator.register<TrainingService>(
      'TrainingService',
      new TrainingService(
        this.serviceLocator.get<IPoseRepository>('IPoseRepository'),
        this.serviceLocator.get<IAIEngineService>('IAIEngineService'),
        this.serviceLocator.get<ICameraService>('ICameraService')
      )
    );
    
    // ... 注册其他依赖
  }
}
```

---

## 6. 依赖注入与测试

### 6.1 可测试性设计

所有依赖通过接口注入，便于单元测试时替换为 Mock 对象。

```typescript
// ✅ 可测试的 UseCase (依赖通过构造函数注入)
// src/application/usecases/training/StartTrainingUseCase.ts
export class StartTrainingUseCase {
  constructor(
    private readonly poseRepository: IPoseRepository,
    private readonly aiEngineService: IAIEngineService,
    private readonly cameraService: ICameraService
  ) {}
  
  async execute(poseId: string): Promise<void> {
    // ...
  }
}

// ✅ 单元测试 (使用 Jest Mock)
// __tests__/usecases/training/StartTrainingUseCase.test.ts
describe('StartTrainingUseCase', () => {
  it('should start training successfully', async () => {
    // 准备 Mock 依赖
    const mockPoseRepository: jest.Mocked<IPoseRepository> = {
      getPoseById: jest.fn().mockResolvedValue(mockPose),
      // ... 其他方法
    };
    
    const mockAIEngineService: jest.Mocked<IAIEngineService> = {
      loadModel: jest.fn().mockResolvedValue(undefined),
      // ... 其他方法
    };
    
    // 注入 Mock 依赖
    const useCase = new StartTrainingUseCase(
      mockPoseRepository,
      mockAIEngineService,
      mockCameraService
    );
    
    await useCase.execute('pose_001');
    
    expect(mockPoseRepository.getPoseById).toHaveBeenCalledWith('pose_001');
    expect(mockAIEngineService.loadModel).toHaveBeenCalled();
  });
});
```

### 6.2 测试替身 (Test Double) 规范

| 替身类型 | 用途 | 示例 |
|----------|------|------|
| **Mock** | 验证行为调用 | `jest.fn().mockReturnValue(...)` |
| **Stub** | 提供固定返回值 | `jest.fn().mockResolvedValue(...)` |
| **Fake** | 轻量级替代实现 | 内存数据库替代 SQLite |
| **Spy** | 记录调用信息 | `jest.spyOn(object, 'method')` |

---

## 7. 模块边界与访问控制

### 7.1 模块导出边界

每个模块通过 `index.ts` 控制对外暴露的 API。

```typescript
// ✅ 正确：src/domain/index.ts 控制领域层对外暴露
export * from './models';
export * from './repositories/interfaces';
export * from './services/interfaces';

// ❌ 错误：暴露内部实现细节
export * from './repositories/interfaces/IPoseRepository';
export * from './services/interfaces/IAIEngineService'; // 应通过统一入口
```

### 7.2 模块可见性规则

| 模块 | 内部可见 | 外部可见 (导出) |
|------|----------|-----------------|
| 表现层 | 所有组件、样式 | 页面组件、全局组件 |
| 应用层 | Store 内部实现 | Store 接口、UseCase 接口、Service 门面 |
| 领域层 | 模型内部细节 | 模型类型、仓储接口、服务接口 |
| 基础设施层 | 所有实现 | 仅通过接口暴露，不直接导出实现类 |

---

## 8. 依赖规则检查工具

### 8.1 ESLint 配置

```javascript
// .eslintrc.js
module.exports = {
  plugins: ['import'],
  rules: {
    // 禁止循环依赖
    'import/no-cycle': ['error', { maxDepth: 5 }],
    
    // 禁止相对路径超过 3 层
    'import/no-useless-path-segments': 'warn',
    
    // 禁止未使用的导入
    'import/no-unused-modules': 'warn',
    
    // 禁止动态 require
    'import/no-dynamic-require': 'error',
    
    // 禁止从外部包导入内部路径
    'import/no-internal-modules': ['warn', {
      allow: ['**/__tests__/**']
    }]
  }
};
```

### 8.2 自定义依赖规则检查 (ESLint Plugin)

```javascript
// .eslintrc.js
module.exports = {
  plugins: ['smartpose-dependency'],
  rules: {
    // 禁止表现层直接依赖基础设施层
    'smartpose-dependency/no-presentation-infrastructure': 'error',
    
    // 禁止应用层直接依赖基础设施层实现
    'smartpose-dependency/no-application-infrastructure-impl': 'error',
    
    // 禁止领域层依赖任何其他层
    'smartpose-dependency/no-domain-dependencies': 'error'
  }
};
```

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 依赖倒置与分层规则的核心设计文档，包结构规范请参考 [Package-Structure-And-Dependencies](./Package-Structure-And-Dependencies.md) Section 5（依赖规则与约束），依赖注入测试请参考 [Integration-And-Contract-Testing](../05-QUAL/Integration-And-Contract-Testing.md) Section 4.2（Mock依赖测试），禁止的反模式请参考 [Forbidden-Libraries-And-AntiPatterns](../03-ENGR/Forbidden-Libraries-And-AntiPatterns.md) Section 4.1（循环依赖反模式）和 Section 4.2（硬编码依赖反模式）。*