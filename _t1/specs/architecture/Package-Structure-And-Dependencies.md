# SmartPose - 架构设计：包结构与依赖管理

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Mobile-App-Layer-Architecture](./Mobile-App-Layer-Architecture.md) — Section 7 (包结构说明), Section 2.1 (表现层), Section 2.2 (应用层), Section 2.3 (领域层), Section 2.4 (基础设施层)
- [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) — Section 5 (与移动应用层集成), Section 5.1 (桥接接口)
- [Cloud-Backend-Microservices](./Cloud-Backend-Microservices.md) — Section 2.3 (姿势库服务), Section 2.4 (市场交易服务), Section 2.5 (数据同步服务)
- [TypeScript-and-RN-Code-Style](../03-ENGR/TypeScript-and-RN-Code-Style.md) — Section 3.1 (TypeScript规范), Section 4.1 (模块导入规范), Section 4.2 (React组件规范)
- [Forbidden-Libraries-And-AntiPatterns](../03-ENGR/Forbidden-Libraries-And-AntiPatterns.md) — Section 3.1 (禁止的库), Section 3.2 (禁止的依赖), Section 4.1 (循环依赖反模式)
- [Dependency-Inversion-and-Rules](./Dependency-Inversion-and-Rules.md) — Section 2 (依赖倒置原则), Section 3 (分层依赖规则), Section 4 (依赖注入规范)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 移动应用的包组织结构、模块划分、依赖管理策略和版本约束，确保：
- 代码组织清晰，职责边界明确
- 依赖关系可控，避免循环依赖
- 第三方库版本统一，避免冲突
- 构建过程可重复，产物可追溯

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **分层隔离** | 表现层 → 应用层 → 领域层 → 基础设施层，依赖方向单向向下 |
| **依赖倒置** | 上层依赖下层的抽象接口，不依赖具体实现 |
| **显式依赖** | 所有外部依赖在 package.json 中显式声明，版本锁定 |
| **最小依赖** | 仅引入必要的库，避免依赖膨胀 |
| **版本统一** | 相同功能的库仅保留一个版本，避免冲突 |

---

## 2. 包组织结构

### 2.1 顶层结构

```
smartpose-mobile/                          # 移动应用根目录
├── package.json                           # 项目配置与依赖声明
├── tsconfig.json                          # TypeScript 编译配置
├── metro.config.js                        # Metro 打包配置
├── babel.config.js                        # Babel 转译配置
├── .eslintrc.js                           # ESLint 代码规范
├── .prettierrc.js                         # Prettier 格式化配置
├── app.json                               # React Native 应用配置
├── index.js                               # 应用入口文件
├── Gemfile                                # iOS CocoaPods 依赖
├── Podfile                                # iOS Pod 依赖
├── android/                               # Android 原生模块
│   ├── app/
│   ├── build.gradle
│   └── settings.gradle
├── ios/                                   # iOS 原生模块
│   ├── SmartPose/
│   ├── SmartPose.xcodeproj
│   └── Podfile
├── src/                                   # 源代码目录
│   ├── app/                               # 应用根配置
│   ├── presentation/                      # 表现层
│   ├── application/                       # 应用层
│   ├── domain/                            # 领域层
│   ├── infrastructure/                    # 基础设施层
│   ├── types/                             # 全局类型定义
│   └── config/                            # 配置文件
├── __tests__/                             # 单元测试
├── e2e/                                   # E2E 测试 (Detox)
└── scripts/                               # 构建与自动化脚本
```

### 2.2 源代码目录详细结构

```
src/
├── app/                                   # 应用根配置 (App Layer Bootstrap)
│   ├── App.tsx                            # 根组件
│   ├── App.styles.ts                      # 根样式
│   ├── navigation/                        # 导航配置
│   │   ├── RootNavigator.tsx              # 根导航器
│   │   ├── TrainingStack.tsx              # 训练流程导航栈
│   │   ├── MarketStack.tsx                # 市场导航栈
│   │   ├── ProfileStack.tsx               # 个人中心导航栈
│   │   ├── CreatorStack.tsx               # 创作者中心导航栈
│   │   └── types.ts                       # 导航参数类型定义
│   ├── providers/                         # 全局 Provider
│   │   ├── ThemeProvider.tsx              # 主题提供者
│   │   ├── StoreProvider.tsx              # 状态管理提供者
│   │   ├── NetworkProvider.tsx            # 网络状态提供者
│   │   ├── ErrorBoundary.tsx              # 错误边界
│   │   └── index.ts                       # Provider 组合导出
│   └── hooks/                             # 应用级 Hooks
│       ├── useAppInit.ts                  # 应用初始化 Hook
│       └── useAppState.ts                 # 应用状态监听 Hook
│
├── presentation/                          # 表现层 (Presentation Layer)
│   ├── pages/                             # 页面组件
│   │   ├── training/                      # 训练相关页面
│   │   │   ├── TrainingPage.tsx
│   │   │   ├── TrainingPage.styles.ts
│   │   │   ├── TrainingPage.types.ts
│   │   │   ├── components/                # 页面级组件
│   │   │   │   ├── CameraView.tsx
│   │   │   │   ├── SkeletonOverlay.tsx
│   │   │   │   ├── MatchIndicator.tsx
│   │   │   │   ├── GuidanceText.tsx
│   │   │   │   ├── PoseProgress.tsx
│   │   │   │   └── ControlButtons.tsx
│   │   │   └── __tests__/
│   │   ├── recommend/                     # 推荐页面
│   │   │   ├── RecommendPage.tsx
│   │   │   ├── RecommendPage.styles.ts
│   │   │   ├── components/
│   │   │   │   ├── DailyRecommendCard.tsx
│   │   │   │   ├── PoseRecommendList.tsx
│   │   │   │   └── RecommendFilter.tsx
│   │   │   └── __tests__/
│   │   ├── marketplace/                   # 市场页面
│   │   │   ├── MarketPage.tsx
│   │   │   ├── PoseDetailPage.tsx
│   │   │   ├── OrderPage.tsx
│   │   │   ├── components/
│   │   │   │   ├── MarketCard.tsx
│   │   │   │   ├── PurchaseButton.tsx
│   │   │   │   ├── ReviewForm.tsx
│   │   │   │   └── RatingStars.tsx
│   │   │   └── __tests__/
│   │   ├── offline/                       # 离线包管理页面
│   │   │   ├── OfflinePackPage.tsx
│   │   │   ├── components/
│   │   │   │   ├── PackageCard.tsx
│   │   │   │   ├── DownloadProgress.tsx
│   │   │   │   └── StorageInfo.tsx
│   │   │   └── __tests__/
│   │   ├── creator/                       # 创作者中心页面
│   │   │   ├── CreatorDashboard.tsx
│   │   │   ├── PoseEditorPage.tsx
│   │   │   ├── components/
│   │   │   │   ├── EarningsChart.tsx
│   │   │   │   ├── SalesStats.tsx
│   │   │   │   └── WithdrawalForm.tsx
│   │   │   └── __tests__/
│   │   └── profile/                       # 个人中心页面
│   │       ├── ProfilePage.tsx
│   │       ├── SettingsPage.tsx
│   │       ├── HistoryPage.tsx
│   │       ├── components/
│   │       │   ├── UserAvatar.tsx
│   │       │   ├── TrainingStats.tsx
│   │       │   └── PreferenceForm.tsx
│   │       └── __tests__/
│   ├── components/                        # 全局可复用组件
│   │   ├── common/                        # 通用基础组件
│   │   │   ├── Button/
│   │   │   │   ├── Button.tsx
│   │   │   │   ├── Button.styles.ts
│   │   │   │   ├── Button.types.ts
│   │   │   │   └── __tests__/
│   │   │   ├── Card/
│   │   │   │   └── ...
│   │   │   ├── Loading/
│   │   │   │   ├── LoadingSpinner.tsx
│   │   │   │   └── SkeletonLoader.tsx
│   │   │   ├── Input/
│   │   │   │   ├── TextInput.tsx
│   │   │   │   ├── SearchBar.tsx
│   │   │   │   └── Selector.tsx
│   │   │   ├── Modal/
│   │   │   │   ├── BaseModal.tsx
│   │   │   │   └── ConfirmationModal.tsx
│   │   │   ├── Toast/
│   │   │   │   ├── Toast.tsx
│   │   │   │   └── ToastContainer.tsx
│   │   │   └── Layout/
│   │   │       ├── ScreenContainer.tsx
│   │   │       └── TabBarIcon.tsx
│   │   ├── pose/                          # 姿势相关组件
│   │   │   ├── PoseCard/
│   │   │   │   ├── PoseCard.tsx
│   │   │   │   ├── PoseCard.styles.ts
│   │   │   │   └── PoseCardSkeleton.tsx
│   │   │   ├── SkeletonOverlay/
│   │   │   │   ├── SkeletonOverlay.tsx
│   │   │   │   ├── SkeletonOverlay.styles.ts
│   │   │   │   ├── KeypointRenderer.tsx
│   │   │   │   └── HeatmapRenderer.tsx
│   │   │   ├── MatchIndicator/
│   │   │   │   ├── MatchIndicator.tsx
│   │   │   │   ├── MatchIndicator.styles.ts
│   │   │   │   └── MatchRing.tsx
│   │   │   ├── PoseDetail/
│   │   │   │   ├── PoseDetailHeader.tsx
│   │   │   │   ├── PoseInstruction.tsx
│   │   │   │   └── PosePreview.tsx
│   │   │   └── PoseList/
│   │   │       ├── PoseList.tsx
│   │   │       └── PoseListFilter.tsx
│   │   └── market/                         # 市场相关组件
│   │       ├── PriceTag/
│   │       │   └── PriceTag.tsx
│   │       ├── RatingDisplay/
│   │       │   └── RatingDisplay.tsx
│   │       ├── CreatorBadge/
│   │       │   └── CreatorBadge.tsx
│   │       └── ReviewItem/
│   │           └── ReviewItem.tsx
│   └── styles/                            # 全局样式
│       ├── colors.ts
│       ├── typography.ts
│       ├── spacing.ts
│       ├── shadows.ts
│       └── index.ts
│
├── application/                           # 应用层 (Application Layer)
│   ├── stores/                            # Zustand 状态管理
│   │   ├── training/
│   │   │   ├── trainingStore.ts
│   │   │   ├── trainingStore.types.ts
│   │   │   └── trainingStore.selectors.ts
│   │   ├── pose/
│   │   │   ├── poseStore.ts
│   │   │   ├── poseStore.types.ts
│   │   │   └── poseStore.selectors.ts
│   │   ├── user/
│   │   │   ├── userStore.ts
│   │   │   ├── userStore.types.ts
│   │   │   └── userStore.selectors.ts
│   │   ├── sync/
│   │   │   ├── syncStore.ts
│   │   │   ├── syncStore.types.ts
│   │   │   └── syncStore.selectors.ts
│   │   ├── market/
│   │   │   ├── marketStore.ts
│   │   │   ├── marketStore.types.ts
│   │   │   └── marketStore.selectors.ts
│   │   ├── network/
│   │   │   ├── networkStore.ts
│   │   │   └── networkStore.types.ts
│   │   └── index.ts                       # 所有 Store 统一导出
│   ├── usecases/                          # 业务用例
│   │   ├── training/
│   │   │   ├── StartTrainingUseCase.ts
│   │   │   ├── CalculateMatchUseCase.ts
│   │   │   ├── CompleteTrainingUseCase.ts
│   │   │   └── __tests__/
│   │   ├── recommendation/
│   │   │   ├── RecommendPosesUseCase.ts
│   │   │   ├── RefreshRecommendUseCase.ts
│   │   │   └── __tests__/
│   │   ├── sync/
│   │   │   ├── SyncTrainingRecordsUseCase.ts
│   │   │   ├── ResolveConflictUseCase.ts
│   │   │   └── __tests__/
│   │   ├── market/
│   │   │   ├── PurchasePoseUseCase.ts
│   │   │   ├── SubmitReviewUseCase.ts
│   │   │   └── __tests__/
│   │   ├── offline/
│   │   │   ├── DownloadPackageUseCase.ts
│   │   │   └── __tests__/
│   │   └── index.ts                       # 所有 UseCase 统一导出
│   └── services/                          # 应用服务 (门面)
│       ├── ServiceLocator.ts              # 服务定位器 (依赖注入)
│       ├── TrainingService.ts             # 训练服务门面
│       ├── RecommendationService.ts       # 推荐服务门面
│       ├── SyncService.ts                 # 同步服务门面
│       ├── MarketService.ts               # 市场服务门面
│       └── AuthService.ts                 # 认证服务门面
│
├── domain/                                # 领域层 (Domain Layer)
│   ├── models/                            # 业务实体模型
│   │   ├── Pose.ts
│   │   ├── Pose.types.ts
│   │   ├── TrainingRecord.ts
│   │   ├── TrainingRecord.types.ts
│   │   ├── UserProfile.ts
│   │   ├── UserProfile.types.ts
│   │   ├── OfflinePackage.ts
│   │   ├── Order.ts
│   │   ├── Review.ts
│   │   ├── SyncConflict.ts
│   │   └── index.ts
│   ├── repositories/                      # 仓储接口 (抽象)
│   │   ├── interfaces/
│   │   │   ├── IPoseRepository.ts
│   │   │   ├── ITrainingRecordRepository.ts
│   │   │   ├── IUserProfileRepository.ts
│   │   │   ├── IOfflinePackageRepository.ts
│   │   │   ├── IOrderRepository.ts
│   │   │   └── ISyncRepository.ts
│   │   └── index.ts
│   └── services/                          # 服务接口 (抽象)
│       ├── interfaces/
│       │   ├── IAIEngineService.ts
│       │   ├── ICameraService.ts
│       │   ├── ISyncService.ts
│       │   ├── IPaymentService.ts
│       │   ├── INotificationService.ts
│       │   └── IAnalyticsService.ts
│       └── index.ts
│
├── infrastructure/                        # 基础设施层 (Infrastructure Layer)
│   ├── datasources/                       # 数据源
│   │   ├── local/                         # 本地数据源
│   │   │   ├── SQLiteDatabase.ts
│   │   │   ├── SQLiteDatabase.types.ts
│   │   │   ├── MMKVStorage.ts
│   │   │   ├── MMKVStorage.types.ts
│   │   │   ├── FileSystem.ts
│   │   │   ├── FileSystem.types.ts
│   │   │   ├── migrations/                # 数据库迁移脚本
│   │   │   │   ├── v1.0.0.sql
│   │   │   │   ├── v1.1.0.sql
│   │   │   │   └── index.ts
│   │   │   └── __tests__/
│   │   └── remote/                        # 远程数据源
│   │       ├── ApiClient.ts
│   │       ├── ApiClient.types.ts
│   │       ├── ApiEndpoints.ts
│   │       ├── interceptors/
│   │       │   ├── authInterceptor.ts
│   │       │   ├── retryInterceptor.ts
│   │       │   └── loggingInterceptor.ts
│   │       └── __tests__/
│   ├── bridges/                           # 原生桥接模块
│   │   ├── camera/
│   │   │   ├── CameraBridge.ts
│   │   │   ├── CameraBridge.types.ts
│   │   │   ├── CameraBridge.android.ts    # Android 实现
│   │   │   ├── CameraBridge.ios.ts        # iOS 实现
│   │   │   └── __tests__/
│   │   ├── ai-engine/
│   │   │   ├── AIEngineBridge.ts
│   │   │   ├── AIEngineBridge.types.ts
│   │   │   ├── AIEngineBridge.android.ts
│   │   │   ├── AIEngineBridge.ios.ts
│   │   │   └── __tests__/
│   │   ├── payment/
│   │   │   ├── PaymentBridge.ts
│   │   │   ├── PaymentBridge.types.ts
│   │   │   ├── PaymentBridge.android.ts
│   │   │   ├── PaymentBridge.ios.ts
│   │   │   └── __tests__/
│   │   ├── biometric/
│   │   │   ├── BiometricBridge.ts
│   │   │   └── ...
│   │   ├── sensors/
│   │   │   ├── SensorBridge.ts
│   │   │   └── ...
│   │   └── index.ts                       # 所有桥接统一导出
│   ├── repositories/                      # 仓储实现
│   │   ├── PoseRepositoryImpl.ts
│   │   ├── TrainingRecordRepositoryImpl.ts
│   │   ├── UserProfileRepositoryImpl.ts
│   │   ├── OfflinePackageRepositoryImpl.ts
│   │   ├── OrderRepositoryImpl.ts
│   │   ├── SyncRepositoryImpl.ts
│   │   └── __tests__/
│   ├── services/                          # 服务实现
│   │   ├── AIEngineServiceImpl.ts
│   │   ├── CameraServiceImpl.ts
│   │   ├── SyncServiceImpl.ts
│   │   ├── PaymentServiceImpl.ts
│   │   ├── NotificationServiceImpl.ts
│   │   ├── AnalyticsServiceImpl.ts
│   │   └── __tests__/
│   └── utils/                             # 工具类
│       ├── logger.ts
│       ├── logger.types.ts
│       ├── encryption.ts
│       ├── encryption.types.ts
│       ├── network.ts
│       ├── network.types.ts
│       ├── validators.ts
│       ├── formatters.ts
│       ├── performance.ts
│       └── __tests__/
│
├── types/                                 # 全局类型定义
│   ├── global.d.ts                        # 全局类型扩展
│   ├── env.d.ts                           # 环境变量类型
│   ├── react-native.d.ts                  # RN 类型增强
│   └── index.ts
│
└── config/                                # 配置管理
    ├── constants.ts                       # 常量定义
    ├── env.ts                             # 环境变量加载
    ├── app.config.ts                      # 应用配置
    ├── feature-flags.ts                   # 特性开关
    └── index.ts
```

---

## 3. 依赖管理

### 3.1 package.json 依赖清单

```json
{
  "name": "smartpose-mobile",
  "version": "1.0.0",
  "private": true,
  "scripts": {
    "android": "react-native run-android",
    "ios": "react-native run-ios",
    "start": "react-native start",
    "test": "jest",
    "lint": "eslint .",
    "format": "prettier --write .",
    "build:android": "cd android && ./gradlew assembleRelease",
    "build:ios": "cd ios && xcodebuild -workspace SmartPose.xcworkspace -scheme SmartPose -configuration Release"
  },
  "dependencies": {
    "react": "18.2.0",
    "react-native": "0.72.6",
    "react-native-safe-area-context": "4.7.1",
    "react-native-screens": "3.22.1",
    "@react-navigation/native": "6.1.7",
    "@react-navigation/stack": "6.3.17",
    "@react-navigation/bottom-tabs": "6.5.8",
    "react-native-gesture-handler": "2.12.0",
    "react-native-reanimated": "3.3.0",
    "zustand": "4.4.1",
    "axios": "1.5.0",
    "react-native-mmkv": "2.10.0",
    "react-native-sqlite-storage": "6.0.1",
    "react-native-fs": "2.20.0",
    "react-native-camera-kit": "13.0.0",
    "react-native-tflite": "1.0.0",
    "react-native-fast-image": "8.6.3",
    "react-native-svg": "13.10.0",
    "react-native-config": "1.5.1",
    "react-native-keychain": "8.0.0",
    "react-native-encrypted-storage": "4.0.3",
    "react-native-push-notification": "8.1.1",
    "react-native-in-app-review": "4.3.2",
    "react-native-device-info": "10.9.0",
    "react-native-permissions": "3.8.0",
    "react-native-sensors": "7.3.6",
    "react-native-video": "5.2.1",
    "react-native-image-picker": "5.3.1",
    "react-native-document-picker": "9.0.1",
    "react-native-share": "10.0.2",
    "react-native-webview": "13.2.2",
    "react-native-linear-gradient": "2.6.2",
    "@react-native-async-storage/async-storage": "1.18.2",
    "react-native-vector-icons": "10.0.0",
    "react-native-gradle-plugin": "0.71.18",
    "react-native-splash-screen": "3.3.0"
  },
  "devDependencies": {
    "@babel/core": "7.22.11",
    "@babel/runtime": "7.22.11",
    "@react-native/eslint-config": "0.72.2",
    "@react-native/metro-config": "0.72.10",
    "@tsconfig/react-native": "3.0.2",
    "@types/jest": "29.5.4",
    "@types/react": "18.2.21",
    "@types/react-native": "0.72.2",
    "@types/react-native-vector-icons": "6.4.13",
    "@typescript-eslint/eslint-plugin": "6.4.1",
    "@typescript-eslint/parser": "6.4.1",
    "babel-jest": "29.6.3",
    "babel-plugin-module-resolver": "5.0.0",
    "eslint": "8.47.0",
    "jest": "29.6.3",
    "jest-environment-jsdom": "29.6.3",
    "metro-react-native-babel-preset": "0.76.7",
    "prettier": "3.0.3",
    "react-test-renderer": "18.2.0",
    "typescript": "5.1.6",
    "@testing-library/react-native": "12.2.0",
    "detox": "20.10.0",
    "jest-circus": "29.6.3"
  }
}
```

### 3.2 依赖分类与说明

| 分类 | 依赖库 | 版本 | 用途 |
|------|--------|------|------|
| **React Native 核心** | react-native | 0.72.6 | RN 核心框架 |
| | react | 18.2.0 | React 核心库 |
| **导航** | @react-navigation/native | 6.1.7 | 导航核心 |
| | @react-navigation/stack | 6.3.17 | 堆栈导航 |
| | @react-navigation/bottom-tabs | 6.5.8 | 底部标签导航 |
| | react-native-gesture-handler | 2.12.0 | 手势处理 |
| | react-native-reanimated | 3.3.0 | 流畅动画 |
| **状态管理** | zustand | 4.4.1 | 轻量级状态管理 |
| **网络通信** | axios | 1.5.0 | HTTP 客户端 |
| **本地存储** | react-native-mmkv | 2.10.0 | 高性能键值存储 |
| | react-native-sqlite-storage | 6.0.1 | SQLite 数据库 |
| | react-native-fs | 2.20.0 | 文件系统访问 |
| | @react-native-async-storage/async-storage | 1.18.2 | 备用键值存储 |
| **硬件桥接** | react-native-camera-kit | 13.0.0 | 摄像头控制 |
| | react-native-tflite | 1.0.0 | TFLite 推理引擎 |
| | react-native-sensors | 7.3.6 | 设备传感器 |
| | react-native-device-info | 10.9.0 | 设备信息 |
| | react-native-permissions | 3.8.0 | 权限管理 |
| **安全** | react-native-keychain | 8.0.0 | 安全凭证存储 |
| | react-native-encrypted-storage | 4.0.3 | 加密存储 |
| **UI 组件** | react-native-fast-image | 8.6.3 | 高性能图片加载 |
| | react-native-svg | 13.10.0 | SVG 渲染 |
| | react-native-vector-icons | 10.0.0 | 图标库 |
| | react-native-linear-gradient | 2.6.2 | 渐变效果 |
| | react-native-safe-area-context | 4.7.1 | 安全区域适配 |
| | react-native-screens | 3.22.1 | 原生屏幕优化 |
| **媒体** | react-native-video | 5.2.1 | 视频播放 |
| | react-native-image-picker | 5.3.1 | 图片选择 |
| | react-native-document-picker | 9.0.1 | 文件选择 |
| **推送与交互** | react-native-push-notification | 8.1.1 | 推送通知 |
| | react-native-in-app-review | 4.3.2 | 应用内评价 |
| | react-native-share | 10.0.2 | 分享功能 |
| **其他** | react-native-config | 1.5.1 | 环境配置 |
| | react-native-webview | 13.2.2 | WebView 嵌入 |
| | react-native-splash-screen | 3.3.0 | 启动屏管理 |
| | react-native-gradle-plugin | 0.71.18 | Gradle 插件 |

---

## 4. 模块导入规范

### 4.1 路径别名配置 (babel-plugin-module-resolver)

```javascript
// babel.config.js
module.exports = {
  presets: ['module:metro-react-native-babel-preset'],
  plugins: [
    [
      'module-resolver',
      {
        root: ['./src'],
        alias: {
          '@app': './src/app',
          '@presentation': './src/presentation',
          '@application': './src/application',
          '@domain': './src/domain',
          '@infrastructure': './src/infrastructure',
          '@types': './src/types',
          '@config': './src/config',
          '@assets': './src/assets',
          '@components': './src/presentation/components',
          '@pages': './src/presentation/pages',
          '@stores': './src/application/stores',
          '@usecases': './src/application/usecases',
          '@models': './src/domain/models',
          '@repositories': './src/domain/repositories',
          '@services': './src/domain/services'
        }
      }
    ]
  ]
};
```

### 4.2 导入示例

```typescript
// ✅ 推荐：使用路径别名，清晰分层
import { Pose } from '@models/Pose';
import { IPoseRepository } from '@repositories/interfaces/IPoseRepository';
import { TrainingStore } from '@stores/training/trainingStore';
import { StartTrainingUseCase } from '@usecases/training/StartTrainingUseCase';
import { TrainingPage } from '@pages/training/TrainingPage';

// ✅ 推荐：同层相对导入
import { MatchIndicator } from './components/MatchIndicator';
import { TrainingPageStyles } from './TrainingPage.styles';

// ❌ 避免：深层相对路径 (../../../../)
import { Pose } from '../../../domain/models/Pose';

// ❌ 避免：跨层直接依赖实现
import { SQLiteDatabase } from '@infrastructure/datasources/local/SQLiteDatabase';
```

---

## 5. 依赖规则与约束

### 5.1 分层依赖规则

| 层级 | 允许依赖的层级 | 禁止依赖的层级 |
|------|----------------|----------------|
| **app** (应用根) | presentation, application, infrastructure | 无 (根层可依赖所有) |
| **presentation** (表现层) | application, domain (接口) | infrastructure (直接), domain (实现) |
| **application** (应用层) | domain (接口), infrastructure (接口) | infrastructure (实现), presentation |
| **domain** (领域层) | 无 (纯净层) | 任何其他层 |
| **infrastructure** (基础设施层) | domain (接口) | presentation, application (仅实现接口) |

### 5.2 禁止的反模式

| 反模式 | 说明 | 检测规则 |
|--------|------|----------|
| **循环依赖** | A 依赖 B，B 依赖 A | ESLint 插件 `import/no-cycle` |
| **跨层直接实现依赖** | 表现层直接使用 SQLite | 代码审查 + ESLint 规则 |
| **违反依赖倒置** | 上层依赖下层具体实现而非接口 | 代码审查 |
| **深度嵌套路径** | `../../../` 超过 3 层 | ESLint `import/no-useless-path-segments` |
| **未使用的依赖** | 引入但未使用的模块 | ESLint `import/no-unused-modules` |

---

## 6. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 移动应用包结构与依赖管理的核心规范文档，分层架构请参考 [Mobile-App-Layer-Architecture](./Mobile-App-Layer-Architecture.md) Section 2 (模块分层详细设计)，依赖倒置原则请参考 [Dependency-Inversion-and-Rules](./Dependency-Inversion-and-Rules.md) Section 2 (依赖倒置原则) 和 Section 3 (分层依赖规则)，编码规范请参考 [TypeScript-and-RN-Code-Style](../03-ENGR/TypeScript-and-RN-Code-Style.md) Section 4.1 (模块导入规范)，禁用库清单请参考 [Forbidden-Libraries-And-AntiPatterns](../03-ENGR/Forbidden-Libraries-And-AntiPatterns.md) Section 3.1 (禁止的库) 和 Section 4.1 (循环依赖反模式)。*