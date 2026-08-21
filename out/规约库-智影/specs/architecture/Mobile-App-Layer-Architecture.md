# SmartPose - 架构设计：移动应用分层架构

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [User-Story-Camera-Guide](./User-Story-Camera-Guide.md) — Section 2.1 (功能验收标准), Section 4.1 (UI布局)
- [TypeScript-and-RN-Code-Style](../03-ENGR/TypeScript-and-RN-Code-Style.md) — Section 3.1 (TypeScript规范), Section 4.2 (React组件规范)
- [CrossPlatform-UI-Framework](../03-ENGR/CrossPlatform-UI-Framework.md) — Section 2.1 (框架选型), Section 4.1 (组件库)
- [Data-Flow-And-State-Topology](./Data-Flow-And-State-Topology.md) — Section 2.1 (移动端状态管理), Section 3.2 (数据流向)
- [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) — Section 2.1 (端侧推理管道), Section 5.1 (移动端集成接口)
- [Battery-and-Thermal-Constraints](../06-NONF/Battery-and-Thermal-Constraints.md) — Section 2.1 (移动端资源约束), Section 3.1 (功耗管理)

---

## 1. 架构概述

### 1.1 架构定位

移动应用层是 SmartPose 系统的用户交互入口和端侧计算核心，负责：
- 摄像头画面采集与预处理
- 端侧 AI 推理调度与管理
- 用户界面渲染与交互
- 本地数据持久化与同步
- 设备传感器数据采集

### 1.2 架构原则

| 原则 | 说明 |
|------|------|
| **分层解耦** | UI、业务逻辑、数据、AI推理严格分层，每层职责单一 |
| **依赖倒置** | 上层依赖下层抽象接口，不依赖具体实现 |
| **单向数据流** | 状态管理遵循单向数据流原则，状态变更可预测、可追踪 |
| **离线优先** | 核心功能在无网络环境下完整可用，网络仅用于同步和增强 |
| **性能优先** | 主线程无阻塞，推理和渲染流水线并行 |
| **可测试性** | 每层接口可 Mock，支持单元测试和集成测试 |

### 1.3 总体分层架构

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                           表现层 (Presentation Layer)                       │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │  Pages (页面)  │  Components (可复用组件)  │  Screens (导航容器)   │  │
│  │  - 训练页面    │  - 骨架覆盖层组件          │  - 底部Tab导航        │  │
│  │  - 推荐页面    │  - 匹配度指示器            │  - 堆栈导航            │  │
│  │  - 市场页面    │  - 姿势卡片                │  - 模态弹窗            │  │
│  │  - 个人中心    │  - 进度条                  │                       │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
├─────────────────────────────────────────────────────────────────────────────┤
│                           应用层 (Application Layer)                       │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │  ViewModels / Hooks (状态管理)  │  UseCases (业务用例)              │  │
│  │  - 训练状态管理                  │  - 开始训练用例                   │  │
│  │  - 推荐状态管理                  │  - 匹配度计算用例                 │  │
│  │  - 用户状态管理                  │  - 姿势推荐用例                   │  │
│  │  - 同步状态管理                  │  - 训练记录同步用例               │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
├─────────────────────────────────────────────────────────────────────────────┤
│                           领域层 (Domain Layer)                            │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │  Models (数据模型)  │  Repositories (仓储接口)  │  Services (服务接口)│  │
│  │  - 姿势模型         │  - 姿势库仓储接口         │  - AI推理服务接口   │  │
│  │  - 训练记录模型     │  - 训练记录仓储接口       │  - 摄像头服务接口   │  │
│  │  - 用户画像模型     │  - 用户画像仓储接口       │  - 同步服务接口     │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
├─────────────────────────────────────────────────────────────────────────────┤
│                           基础设施层 (Infrastructure Layer)                 │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │  数据源 (Data Sources)  │  原生桥接 (Native Bridges)  │  工具类      │  │
│  │  - 本地SQLite           │  - 摄像头桥接               │  - 日志工具   │  │
│  │  - 本地文件系统         │  - AI推理引擎桥接           │  - 网络工具   │  │
│  │  - 云端API客户端        │  - 传感器桥接               │  - 加密工具   │  │
│  │  - 缓存（MMKV）         │  - 存储桥接                 │              │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
├─────────────────────────────────────────────────────────────────────────────┤
│                           平台层 (Platform Layer)                          │
│  ┌──────────────────────────────────────────────────────────────────────┐  │
│  │  React Native 框架  │  原生模块 (Android/iOS)  │  第三方SDK          │  │
│  │  - React 渲染引擎   │  - Camera2 (Android)     │  - 支付SDK          │  │
│  │  - 样式系统         │  - AVFoundation (iOS)    │  - 分析SDK          │  │
│  │  - 事件系统         │  - TFLite GPU Delegate   │  - 推送SDK          │  │
│  └──────────────────────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## 2. 模块分层详细设计

### 2.1 表现层 (Presentation Layer)

| 模块 | 职责 | 关键技术 | 关联用户故事 |
|------|------|----------|-------------|
| **Pages** | 页面级容器，组合多个组件完成页面功能 | React.FC, useLayoutEffect | User-Story-Camera-Guide Section 4.1 |
| **Components** | 可复用的UI组件，无业务逻辑 | React.memo, StyleSheet | User-Story-Camera-Guide Section 4.2 |
| **Navigation** | 路由管理和页面跳转 | React Navigation 6.x | — |
| **HOCs** | 高阶组件（权限守卫、性能监控等） | React.forwardRef | — |

**核心页面列表**：

| 页面名称 | 路由路径 | 功能描述 | 关联GWT |
|----------|----------|----------|---------|
| 训练页面 | `/training` | 摄像头预览 + 骨架覆盖 + 匹配度显示 | GWT-CAM-001, GWT-MAT-001 |
| 推荐页面 | `/recommend` | 姿势推荐列表 + 今日推荐 | GWT-PRE-001 |
| 离线包管理 | `/offline` | 离线包下载/更新/删除管理 | GWT-SYNC-001 |
| 市场首页 | `/marketplace` | 姿势市场浏览 + 搜索 | GWT-MKT-001 |
| 姿势详情 | `/pose/:id` | 姿势详情展示 + 购买 | GWT-MKT-001 |
| 创作者中心 | `/creator` | 创作者数据看板 + 提现 | GWT-MKT-001 |
| 个人中心 | `/profile` | 用户设置 + 训练历史 | — |

### 2.2 应用层 (Application Layer)

| 模块 | 职责 | 技术方案 | 关联架构文档 |
|------|------|----------|-------------|
| **状态管理** | 全局和局部状态管理 | Zustand / Jotai（原子化状态） | Data-Flow-And-State-Topology Section 2.1 |
| **UseCases** | 业务用例编排 | 自定义Hooks / Service层 | — |
| **导航状态** | 当前路由和导航状态管理 | React Navigation 状态管理 | — |
| **全局状态** | 用户信息、应用配置、网络状态 | Zustand Store（持久化） | — |

**核心状态 Store**：

| Store名称 | 管理状态 | 持久化 |
|-----------|----------|--------|
| `useTrainingStore` | 当前训练状态、匹配度、进度、姿势数据 | 否（内存） |
| `usePoseStore` | 已下载姿势包、姿势库索引 | 是（MMKV） |
| `useUserStore` | 用户画像、训练目标、偏好设置 | 是（MMKV） |
| `useSyncStore` | 同步状态、待同步记录数、冲突列表 | 是（MMKV） |
| `useMarketStore` | 市场姿势列表、购买记录、评价 | 是（MMKV + 网络） |
| `useNetworkStore` | 网络连接状态、网络类型 | 否（内存） |

**核心 UseCases**：

| UseCase名称 | 功能描述 | 关联用户故事 |
|-------------|----------|-------------|
| `StartTrainingUseCase` | 初始化摄像头 + 加载姿势数据 + 启动推理 | User-Story-Camera-Guide Section 3.1 |
| `CalculateMatchUseCase` | 计算匹配度 + 识别偏差 + 生成指导文字 | User-Story-Pose-Recommendation Section 3.1 |
| `RecommendPosesUseCase` | 基于用户画像和历史生成推荐列表 | User-Story-Pose-Recommendation Section 3.2 |
| `SyncTrainingRecordsUseCase` | 缓存训练记录 + 冲突检测 + 云端上传 | GWT-SYNC-001 Section 3 |
| `PurchasePoseUseCase` | 支付流程 + 姿势包入库 + 订单生成 | User-Story-Marketplace Section 5.2 |

### 2.3 领域层 (Domain Layer)

| 模块 | 职责 | 关键接口 | 关联数据模型 |
|------|------|----------|-------------|
| **Models** | 业务数据模型定义 | TypeScript interfaces / classes | User-Story-Pose-Management Section 4.1 |
| **Repositories** | 数据访问抽象接口 | CRUD + 自定义查询 | — |
| **Services** | 核心服务抽象接口 | 定义服务契约 | — |

**核心 Models**：

| Model名称 | 字段概要 | 关联文档 |
|-----------|----------|----------|
| `Pose` | pose_id, name, type, difficulty, keypoints, model_url | User-Story-Pose-Management Section 4.1 |
| `TrainingRecord` | record_id, pose_id, match_score, duration, completed_at | GWT-SYNC-001 Section 7.1 |
| `UserProfile` | user_id, training_goal, level, preferences | User-Story-Pose-Recommendation Section 5.1 |
| `OfflinePackage` | pose_id, version, size, download_status | User-Story-Offline-PosePack Section 4.2 |
| `MarketOrder` | order_id, pose_id, price, payment_status, refund_status | User-Story-Marketplace Section 4.2 |

**核心 Repository 接口**：

```typescript
// 姿势库仓储接口
interface IPoseRepository {
  getPoseById(id: string): Promise<Pose>;
  getPosesByType(type: PoseType): Promise<Pose[]>;
  getOfflinePoses(): Promise<Pose[]>;  // 已下载到本地的姿势
  searchPoses(keyword: string): Promise<Pose[]>;
  savePose(pose: Pose): Promise<void>;
  deletePose(id: string): Promise<void>;
}

// 训练记录仓储接口
interface ITrainingRecordRepository {
  saveRecord(record: TrainingRecord): Promise<void>;
  getPendingRecords(): Promise<TrainingRecord[]>;  // 待同步
  getHistory(limit: number): Promise<TrainingRecord[]>;
  markAsSynced(recordIds: string[]): Promise<void>;
  getRecordById(id: string): Promise<TrainingRecord | null>;
}

// 用户画像仓储接口
interface IUserProfileRepository {
  getProfile(): Promise<UserProfile>;
  updateProfile(profile: Partial<UserProfile>): Promise<void>;
  resetProfile(): Promise<void>;
}
```

### 2.4 基础设施层 (Infrastructure Layer)

| 模块 | 职责 | 技术方案 | 关联文档 |
|------|------|----------|----------|
| **本地数据库** | 训练记录、姿势索引持久化 | SQLite (react-native-sqlite-storage) | Local-Storage-Cache-Architecture Section 3.1 |
| **键值存储** | 用户设置、缓存数据 | MMKV (react-native-mmkv) | Local-Storage-Cache-Architecture Section 4.2 |
| **文件存储** | 姿势包文件、模型文件 | 原生文件系统 (RNFS) | — |
| **网络客户端** | 云端API通信 | Axios + 重试拦截器 | Edge-Cloud-Protocol-Specs Section 5 |
| **摄像头桥接** | 原生摄像头控制 | react-native-camera-kit | — |
| **AI引擎桥接** | TFLite推理调度 | react-native-tflite (自定义桥接) | Edge-AI-Pipeline-Architecture Section 5.1 |
| **传感器桥接** | 陀螺仪/加速度计 | react-native-sensors | — |
| **加密工具** | 数据加密/解密 | react-native-encrypted-storage | — |

**关键桥接模块接口**：

```typescript
// 摄像头桥接接口
interface ICameraBridge {
  startCamera(config: CameraConfig): Promise<void>;
  stopCamera(): Promise<void>;
  switchCamera(): Promise<void>;
  captureFrame(): Promise<ImageData>;
  setFrameListener(listener: (frame: ImageData) => void): void;
  getCurrentFPS(): number;
}

// AI推理引擎桥接接口
interface IAIEngineBridge {
  loadModel(modelPath: string): Promise<void>;
  unloadModel(): Promise<void>;
  infer(frame: ImageData): Promise<Keypoint[]>;
  getInferenceLatency(): number;  // 返回最近一次推理延迟
  setDelegate(delegateType: 'GPU' | 'CPU' | 'NPU'): Promise<void>;
  isModelLoaded(): boolean;
}
```

---

## 3. 跨平台适配策略

### 3.1 平台差异抽象层

| 平台差异点 | Android 实现 | iOS 实现 | 统一抽象 |
|-----------|-------------|---------|----------|
| 摄像头API | Camera2 | AVFoundation | `ICameraBridge` |
| 推理加速 | TFLite GPU Delegate (OpenGL) | TFLite GPU Delegate (Metal) | `IAIEngineBridge` |
| 生物识别 | Fingerprint / Face Unlock | Face ID / Touch ID | `IBiometricBridge` |
| 推送通知 | FCM | APNs | `IPushBridge` |
| 应用内支付 | Google Play Billing | StoreKit 2 | `IPaymentBridge` |
| 文件系统 | Android Scoped Storage | iOS Sandbox | `IFileBridge` |

### 3.2 平台特定代码组织

```
src/
├── bridges/
│   ├── __tests__/
│   ├── android/
│   │   ├── CameraBridge.android.ts
│   │   ├── AIEngineBridge.android.ts
│   │   └── PaymentBridge.android.ts
│   ├── ios/
│   │   ├── CameraBridge.ios.ts
│   │   ├── AIEngineBridge.ios.ts
│   │   └── PaymentBridge.ios.ts
│   └── index.ts  // 统一导出，根据平台自动加载
├── native-modules/
│   ├── android/
│   │   └── ... (原生Java/Kotlin代码)
│   └── ios/
│       └── ... (原生Objective-C/Swift代码)
```

---

## 4. UI渲染与性能优化策略

### 4.1 渲染性能优化

| 策略 | 实现方式 | 目标 | 关联文档 |
|------|----------|------|----------|
| **帧率控制** | 使用 requestAnimationFrame 控制渲染循环，匹配推理帧率 | ≥ 25 FPS | User-Story-Camera-Guide Section 2.2 |
| **骨架覆盖层独立渲染** | 骨架覆盖层使用 Canvas / Skia 独立渲染层，与UI层分离 | 覆盖层渲染 < 16ms | — |
| **组件Memoization** | React.memo + useMemo + useCallback 减少不必要的重渲染 | 减少 50% 重渲染 | — |
| **FlatList优化** | 推荐列表使用 FlatList 虚拟滚动 + 窗口渲染 | 列表滚动 60 FPS | — |
| **图片懒加载** | 姿势缩略图使用 react-native-fast-image + 缓存 | 详情页加载 < 800ms | User-Story-Pose-Recommendation Section 2.2 |

### 4.2 资源管理

| 资源类型 | 管理策略 | 清理触发 |
|----------|----------|----------|
| **视频帧缓冲区** | 环形缓冲区（Ring Buffer），最多保留 3 帧 | 帧处理完成即释放 |
| **推理引擎实例** | 单例模式，按需加载 | 应用进入后台 5 分钟后释放 |
| **模型文件** | 按姿势包加载，LRU 缓存策略（最多 3 个） | 新姿势加载时淘汰最久未使用 |
| **UI图片缓存** | 最大 50MB，LRU 策略 | 超过阈值清理最旧 20% |

---

## 5. 错误处理与日志

### 5.1 错误处理分层策略

| 层级 | 错误类型 | 处理策略 | 用户感知 |
|------|----------|----------|----------|
| **UI层** | 渲染错误、交互异常 | React Error Boundary | 降级UI + 错误提示 |
| **应用层** | 业务逻辑异常（如匹配度计算失败） | 优雅降级 + 重试 | 功能降级提示 |
| **领域层** | 数据验证失败、状态不一致 | 日志记录 + 状态回滚 | 无（静默处理） |
| **基础设施层** | 网络超时、文件IO错误 | 重试 + 降级（离线模式） | 网络错误提示 |

### 5.2 日志规范

| 日志级别 | 使用场景 | 输出目标 |
|----------|----------|----------|
| **DEBUG** | 开发调试信息（推理延迟、状态变化） | Console + 日志文件（仅开发） |
| **INFO** | 关键业务事件（训练开始/完成、同步成功） | Console + 日志文件 + 云端（可选） |
| **WARN** | 非致命异常（网络超时、缓存命中失败） | Console + 日志文件 |
| **ERROR** | 致命错误（摄像头启动失败、模型加载失败） | Console + 日志文件 + 云端上报 |

---

## 6. 启动流程与依赖初始化

### 6.1 应用启动序列

```
[应用启动 (冷启动)]
    ↓
[初始化 React Native 引擎]
    ↓
[加载 JavaScript Bundle]
    ↓
[初始化 App 根组件]
    ↓
┌─────────────────────────────────────────────────────┐
│  并行初始化任务                                      │
│  ├─ 初始化日志系统 (同步)                           │
│  ├─ 加载配置 (同步)                                │
│  ├─ 初始化本地数据库 (异步)                        │
│  ├─ 初始化网络客户端 (异步)                        │
│  ├─ 检查离线包 (异步)                              │
│  ├─ 恢复用户会话 (异步)                            │
│  ├─ 检查待同步记录 (异步)                          │
│  └─ 初始化分析SDK (异步)                           │
└─────────────────────────────────────────────────────┘
    ↓
[渲染首页（骨架屏）]
    ↓
[首页数据加载完成后渲染完整界面]
    ↓
[应用就绪]
```

### 6.2 关键依赖初始化超时配置

| 依赖模块 | 超时时间 | 降级策略 |
|----------|----------|----------|
| 本地数据库初始化 | 3 秒 | 使用内存数据库降级 |
| 网络客户端初始化 | 5 秒 | 离线模式启动 |
| 离线包扫描 | 10 秒 | 继续启动，后台扫描 |
| 用户会话恢复 | 2 秒 | 游客模式启动 |

---

## 7. 包结构说明

```
src/
├── app/                           # 应用根配置
│   ├── App.tsx                    # 根组件
│   ├── navigation/                # 导航配置
│   │   ├── RootNavigator.tsx
│   │   ├── TrainingStack.tsx
│   │   └── MarketStack.tsx
│   └── providers/                 # 全局Provider
│       ├── ThemeProvider.tsx
│       ├── NetworkProvider.tsx
│       └── StoreProvider.tsx
├── presentation/                  # 表现层 (UI)
│   ├── pages/
│   │   ├── training/
│   │   │   ├── TrainingPage.tsx
│   │   │   ├── TrainingPage.styles.ts
│   │   │   └── components/
│   │   ├── recommend/
│   │   ├── marketplace/
│   │   ├── offline/
│   │   └── profile/
│   ├── components/                # 可复用UI组件
│   │   ├── common/
│   │   │   ├── Button/
│   │   │   ├── Card/
│   │   │   └── Loading/
│   │   ├── pose/
│   │   │   ├── SkeletonOverlay/
│   │   │   ├── MatchIndicator/
│   │   │   └── PoseCard/
│   │   └── training/
│   │       ├── GuidanceText/
│   │       └── ProgressBar/
│   └── hooks/                     # 表现层Hooks
│       ├── useTraining.ts
│       ├── useRecommendation.ts
│       └── useOffline.ts
├── application/                   # 应用层
│   ├── stores/
│   │   ├── useTrainingStore.ts
│   │   ├── usePoseStore.ts
│   │   ├── useUserStore.ts
│   │   ├── useSyncStore.ts
│   │   └── useMarketStore.ts
│   ├── usecases/
│   │   ├── StartTrainingUseCase.ts
│   │   ├── CalculateMatchUseCase.ts
│   │   ├── RecommendPosesUseCase.ts
│   │   └── SyncTrainingRecordsUseCase.ts
│   └── services/
│       └── ServiceLocator.ts
├── domain/                        # 领域层
│   ├── models/
│   │   ├── Pose.ts
│   │   ├── TrainingRecord.ts
│   │   ├── UserProfile.ts
│   │   └── OfflinePackage.ts
│   ├── repositories/
│   │   ├── interfaces/
│   │   │   ├── IPoseRepository.ts
│   │   │   ├── ITrainingRecordRepository.ts
│   │   │   └── IUserProfileRepository.ts
│   │   └── implementations/       # 具体实现在基础设施层
│   └── services/
│       ├── interfaces/
│       │   ├── IAIEngineService.ts
│       │   ├── ICameraService.ts
│       │   └── ISyncService.ts
│       └── implementations/       # 具体实现在基础设施层
├── infrastructure/                # 基础设施层
│   ├── datasources/
│   │   ├── local/
│   │   │   ├── SQLiteDatabase.ts
│   │   │   ├── MMKVStorage.ts
│   │   │   └── FileSystem.ts
│   │   └── remote/
│   │       ├── ApiClient.ts
│   │       └── ApiEndpoints.ts
│   ├── bridges/
│   │   ├── CameraBridge.ts
│   │   ├── AIEngineBridge.ts
│   │   ├── PaymentBridge.ts
│   │   └── index.ts
│   ├── repositories/              # Repository具体实现
│   │   ├── PoseRepositoryImpl.ts
│   │   ├── TrainingRecordRepositoryImpl.ts
│   │   └── UserProfileRepositoryImpl.ts
│   └── utils/
│       ├── logger.ts
│       ├── network.ts
│       ├── encryption.ts
│       └── validators.ts
├── types/                         # 全局类型定义
│   ├── index.ts
│   └── env.d.ts
└── config/                        # 配置文件
    ├── constants.ts
    ├── env.ts
    └── app.config.ts
```

---

## 8. 依赖关系总结

### 8.1 上层依赖下层（依赖倒置）

```
Presentation Layer
       ↓ 依赖（接口）
Application Layer
       ↓ 依赖（接口）
Domain Layer
       ↓ 依赖（接口）
Infrastructure Layer
       ↓ 依赖
Platform Layer (RN / 原生)
```

### 8.2 关键依赖注入

所有跨层依赖通过依赖注入（DI）实现，避免硬编码依赖。使用 `ServiceLocator` 或 `InversifyJS` 管理依赖注入。

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 移动应用分层架构的核心设计文档，UI实现规范请参考 [CrossPlatform-UI-Framework](../03-ENGR/CrossPlatform-UI-Framework.md) Section 2.1（框架选型）和 Section 4.1（组件库），TypeScript编码规范请参考 [TypeScript-and-RN-Code-Style](../03-ENGR/TypeScript-and-RN-Code-Style.md) Section 3.1（TypeScript规范）和 Section 4.2（React组件规范），状态管理请参考 [Data-Flow-And-State-Topology](./Data-Flow-And-State-Topology.md) Section 2.1（移动端状态管理），端侧AI集成请参考 [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) Section 2.1（端侧推理管道），性能约束请参考 [Battery-and-Thermal-Constraints](../06-NONF/Battery-and-Thermal-Constraints.md) Section 2.1（移动端资源约束）。*