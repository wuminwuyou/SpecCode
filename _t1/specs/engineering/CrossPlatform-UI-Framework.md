# SmartPose - 工程规范：跨平台 UI 框架选型与规范

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Mobile-App-Layer-Architecture](./Mobile-App-Layer-Architecture.md) — Section 2.1 (表现层), Section 4 (UI渲染与性能优化策略)
- [User-Story-Camera-Guide](./User-Story-Camera-Guide.md) — Section 4 (UI/UX 设计要点), Section 4.1 (界面布局)
- [TypeScript-and-RN-Code-Style](../03-ENGR/TypeScript-and-RN-Code-Style.md) — Section 4.2 (React组件规范), Section 4.3 (样式规范)
- [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) — Section 5 (与移动应用层集成)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 移动应用的跨平台 UI 框架选型、组件设计规范、样式系统和性能优化策略，确保：
- iOS 和 Android 平台 UI 体验一致且原生
- 组件可复用、可维护、可测试
- 渲染性能满足实时训练场景要求
- 开发效率高，团队协作顺畅

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **跨平台优先** | 核心 UI 代码复用率 > 90%，平台特定代码仅在必要时使用 |
| **原生体验** | 使用原生组件和手势，保持各平台操作习惯一致 |
| **性能敏感** | 训练页面渲染帧率 ≥ 25 FPS，列表滚动 60 FPS |
| **设计系统驱动** | 所有 UI 基于统一设计系统 (颜色/字体/间距/组件) |
| **可测试性** | UI 组件支持单元测试和快照测试 |

---

## 2. 框架选型

### 2.1 核心框架决策

| 决策项 | 选型 | 版本 | 选型理由 |
|--------|------|------|----------|
| **跨平台框架** | React Native | 0.72.6 | 成熟生态、热更新支持、性能满足要求 |
| **UI 渲染引擎** | React | 18.2.0 | Concurrent 模式、Suspense、Hooks |
| **样式方案** | StyleSheet (RN 内置) | — | 原生样式、编译时优化、无运行时开销 |
| **动画方案** | React Native Reanimated | 3.3.0 | 原生驱动动画、60 FPS、手势联动 |
| **手势处理** | React Native Gesture Handler | 2.12.0 | 原生手势响应、与 Reanimated 集成 |
| **导航方案** | React Navigation 6 | 6.1.7 | 跨平台一致、深度集成、社区活跃 |
| **组件库 (基础)** | React Native Elements | — | 基础组件封装 (备选: 自建) |
| **图标库** | React Native Vector Icons | 10.0.0 | 丰富图标集、自定义字体支持 |

### 2.2 框架架构

```
┌─────────────────────────────────────────────────────────────────────────────────┐
│                           React Native 应用                                     │
├─────────────────────────────────────────────────────────────────────────────────┤
│                                                                                 │
│  ┌──────────────────────────────────────────────────────────────────────────┐  │
│  │   JavaScript 层                                                         │  │
│  │   ┌─────────────────────────────────────────────────────────────────┐   │  │
│  │   │  UI 组件 (React)                                               │   │  │
│  │   │  - 页面组件 (Pages)                                            │   │  │
│  │   │  - 可复用组件 (Components)                                     │   │  │
│  │   │  - 布局组件 (Layout)                                           │   │  │
│  │   └─────────────────────────────────────────────────────────────────┘   │  │
│  │   ┌─────────────────────────────────────────────────────────────────┐   │  │
│  │   │  状态管理 (Zustand) + 业务逻辑 (UseCases)                     │   │  │
│  │   └─────────────────────────────────────────────────────────────────┘   │  │
│  │   ┌─────────────────────────────────────────────────────────────────┐   │  │
│  │   │  样式系统 (StyleSheet + 主题)                                  │   │  │
│  │   └─────────────────────────────────────────────────────────────────┘   │  │
│  └──────────────────────────────────────────────────────────────────────────┘  │
│                                          │                                     │
│                                          ▼                                     │
│  ┌──────────────────────────────────────────────────────────────────────────┐  │
│  │   桥接层 (React Native Bridge)                                         │  │
│  │   - 原生模块调用 (Camera, TFLite, Storage, etc.)                      │  │
│  │   - 事件发射 (生命周期, 传感器, 推送)                                  │  │
│  └──────────────────────────────────────────────────────────────────────────┘  │
│                                          │                                     │
│  ┌────────────────────┐                 ┌────────────────────┐                 │
│  │   Android 原生层    │                 │   iOS 原生层       │                 │
│  │   - Activity       │                 │   - ViewController │                 │
│  │   - Fragment       │                 │   - UIView         │                 │
│  │   - 原生组件       │                 │   - UIKit组件      │                 │
│  └────────────────────┘                 └────────────────────┘                 │
│                                                                                 │
└─────────────────────────────────────────────────────────────────────────────────┘
```

---

## 3. UI 组件设计规范

### 3.1 组件分类与层次

| 分类 | 描述 | 示例 | 复用范围 |
|------|------|------|----------|
| **原子组件 (Atoms)** | 最小 UI 单元，无业务逻辑 | Button, Text, Input, Icon | 全局 |
| **分子组件 (Molecules)** | 组合原子组件，有简单交互 | SearchBar, Card, FormField | 全局/模块 |
| **有机体组件 (Organisms)** | 复杂组合，有状态管理 | PoseCard, MatchIndicator, FilterBar | 模块内 |
| **模板组件 (Templates)** | 页面布局骨架 | TrainingLayout, MarketLayout | 页面级 |
| **页面组件 (Pages)** | 完整页面，组合模板+有机体 | TrainingPage, MarketPage | 路由级 |

### 3.2 组件命名规范

| 类型 | 命名规范 | 示例 |
|------|----------|------|
| 原子组件 | `{Name}` | `Button.tsx`, `Text.tsx`, `Input.tsx` |
| 分子组件 | `{Feature}{Name}` | `SearchBar.tsx`, `PoseCard.tsx` |
| 有机体组件 | `{Feature}{Name}` | `MatchIndicator.tsx`, `SkeletonOverlay.tsx` |
| 页面组件 | `{Feature}Page` | `TrainingPage.tsx`, `MarketPage.tsx` |
| 组件样式 | `{Name}.styles.ts` | `Button.styles.ts` |
| 组件类型 | `{Name}.types.ts` | `Button.types.ts` |

### 3.3 组件文件结构

```
Button/
├── Button.tsx              # 组件主文件
├── Button.styles.ts        # 样式定义
├── Button.types.ts         # TypeScript 类型
├── Button.test.tsx         # 单元测试
└── index.ts                # 统一导出
```

### 3.4 组件接口设计规范

```typescript
// ✅ 正确：清晰的接口设计
// Button.types.ts
export interface ButtonProps {
  /** 按钮显示文本 */
  label: string;
  /** 按钮类型 */
  variant?: 'primary' | 'secondary' | 'outline' | 'ghost';
  /** 按钮尺寸 */
  size?: 'small' | 'medium' | 'large';
  /** 是否加载中 */
  loading?: boolean;
  /** 是否禁用 */
  disabled?: boolean;
  /** 点击回调 */
  onPress?: () => void;
  /** 测试ID */
  testID?: string;
  /** 自定义样式 */
  style?: ViewStyle | ViewStyle[];
}

// ❌ 避免：缺少类型、过于宽泛
export interface ButtonProps {
  label: string;
  variant: string;  // 应使用联合类型
  onPress: Function;  // 应使用具体类型
  style: any;  // 应使用具体样式类型
}
```

### 3.5 组件性能优化规范

```typescript
// ✅ 正确：使用 React.memo 避免不必要的重渲染
// PoseCard.tsx
import React, { memo } from 'react';
import { View, Text, Image } from 'react-native';

export const PoseCard = memo<PoseCardProps>(({ pose, onPress }) => {
  // 组件实现
  return (
    <TouchableOpacity onPress={onPress}>
      <Image source={{ uri: pose.thumbnailUrl }} />
      <Text>{pose.name}</Text>
    </TouchableOpacity>
  );
});

// ✅ 正确：使用 useCallback 稳定回调引用
const handlePress = useCallback(() => {
  onPoseSelect(pose.id);
}, [pose.id, onPoseSelect]);

// ✅ 正确：使用 useMemo 缓存计算值
const formattedPrice = useMemo(() => {
  return `$${pose.price.toFixed(2)}`;
}, [pose.price]);
```

---

## 4. 样式系统

### 4.1 主题定义

```typescript
// src/presentation/styles/colors.ts
export const colors = {
  // 主色
  primary: {
    main: '#5B6EFF',
    light: '#8A9BFF',
    dark: '#3A4FDB',
    50: '#F0F2FF',
    100: '#E0E4FF',
    200: '#BCC4FF',
    300: '#99A3FF',
    400: '#5B6EFF',
    500: '#3A4FDB',
    600: '#283BB5',
    700: '#1A298F',
    800: '#0E1A6B',
    900: '#060E47',
  },
  // 语义色
  success: '#00D26A',
  warning: '#FFB800',
  error: '#FF4444',
  info: '#4A90D9',
  // 中性色
  neutral: {
    50: '#FAFAFA',
    100: '#F5F5F5',
    200: '#EEEEEE',
    300: '#E0E0E0',
    400: '#BDBDBD',
    500: '#9E9E9E',
    600: '#757575',
    700: '#616161',
    800: '#424242',
    900: '#212121',
  },
  // 背景色
  background: {
    primary: '#FFFFFF',
    secondary: '#F8F9FC',
    tertiary: '#F0F2FF',
    dark: '#1A1A2E',
  },
  // 文本色
  text: {
    primary: '#1A1A2E',
    secondary: '#616161',
    tertiary: '#9E9E9E',
    inverse: '#FFFFFF',
    link: '#5B6EFF',
  },
} as const;

// src/presentation/styles/typography.ts
export const typography = {
  fontFamily: {
    regular: 'System',
    medium: 'System-Medium',
    bold: 'System-Bold',
    mono: 'System-Mono',
  },
  fontSize: {
    xs: 10,
    sm: 12,
    md: 14,
    lg: 16,
    xl: 18,
    '2xl': 20,
    '3xl': 24,
    '4xl': 28,
    '5xl': 32,
  },
  lineHeight: {
    xs: 14,
    sm: 18,
    md: 20,
    lg: 24,
    xl: 28,
    '2xl': 30,
    '3xl': 34,
    '4xl': 38,
    '5xl': 42,
  },
  fontWeight: {
    normal: '400' as const,
    medium: '500' as const,
    semibold: '600' as const,
    bold: '700' as const,
  },
} as const;

// src/presentation/styles/spacing.ts
export const spacing = {
  0: 0,
  1: 4,
  2: 8,
  3: 12,
  4: 16,
  5: 20,
  6: 24,
  7: 28,
  8: 32,
  9: 40,
  10: 48,
  12: 56,
  14: 64,
  16: 72,
  20: 80,
  24: 96,
  28: 112,
  32: 128,
} as const;

// src/presentation/styles/shadow.ts
export const shadows = {
  none: {
    shadowColor: 'transparent',
    shadowOffset: { width: 0, height: 0 },
    shadowOpacity: 0,
    shadowRadius: 0,
    elevation: 0,
  },
  xs: {
    shadowColor: '#000000',
    shadowOffset: { width: 0, height: 1 },
    shadowOpacity: 0.05,
    shadowRadius: 2,
    elevation: 1,
  },
  sm: {
    shadowColor: '#000000',
    shadowOffset: { width: 0, height: 2 },
    shadowOpacity: 0.08,
    shadowRadius: 4,
    elevation: 2,
  },
  md: {
    shadowColor: '#000000',
    shadowOffset: { width: 0, height: 4 },
    shadowOpacity: 0.12,
    shadowRadius: 8,
    elevation: 4,
  },
  lg: {
    shadowColor: '#000000',
    shadowOffset: { width: 0, height: 8 },
    shadowOpacity: 0.16,
    shadowRadius: 16,
    elevation: 8,
  },
  xl: {
    shadowColor: '#000000',
    shadowOffset: { width: 0, height: 16 },
    shadowOpacity: 0.20,
    shadowRadius: 32,
    elevation: 16,
  },
} as const;
```

### 4.2 样式创建工具

```typescript
// src/presentation/styles/createStyles.ts
import { StyleSheet } from 'react-native';
import { colors, typography, spacing, shadows } from './index';

type Theme = {
  colors: typeof colors;
  typography: typeof typography;
  spacing: typeof spacing;
  shadows: typeof shadows;
};

export const theme: Theme = {
  colors,
  typography,
  spacing,
  shadows,
};

// 创建带主题的样式
export function createStyles<T extends StyleSheet.NamedStyles<T>>(
  styles: (theme: Theme) => T | StyleSheet.NamedStyles<T>
) {
  return StyleSheet.create(styles(theme));
}

// 使用示例
// Button.styles.ts
import { createStyles } from '@presentation/styles/createStyles';

export const styles = createStyles(({ colors, typography, spacing, shadows }) => ({
  container: {
    borderRadius: 8,
    paddingHorizontal: spacing[4],
    paddingVertical: spacing[3],
    backgroundColor: colors.primary.main,
    shadowColor: shadows.sm.shadowColor,
    shadowOffset: shadows.sm.shadowOffset,
    shadowOpacity: shadows.sm.shadowOpacity,
    shadowRadius: shadows.sm.shadowRadius,
    elevation: shadows.sm.elevation,
  },
  label: {
    fontSize: typography.fontSize.md,
    fontWeight: typography.fontWeight.medium,
    color: colors.text.inverse,
    textAlign: 'center',
  },
  // 变体样式
  primary: {
    backgroundColor: colors.primary.main,
  },
  secondary: {
    backgroundColor: colors.neutral[200],
  },
  outline: {
    backgroundColor: 'transparent',
    borderWidth: 1,
    borderColor: colors.primary.main,
  },
  // 尺寸变体
  small: {
    paddingHorizontal: spacing[2],
    paddingVertical: spacing[1],
    borderRadius: 4,
  },
  large: {
    paddingHorizontal: spacing[6],
    paddingVertical: spacing[4],
    borderRadius: 12,
  },
  // 状态样式
  disabled: {
    opacity: 0.5,
  },
  loading: {
    opacity: 0.7,
  },
}));
```

### 4.3 样式命名与组织

| 样式类别 | 命名规范 | 示例 |
|----------|----------|------|
| 容器样式 | `container` | 组件最外层容器 |
| 内部布局 | `{element}Container` | `headerContainer`, `bodyContainer` |
| 文本样式 | `{element}Text` | `titleText`, `descriptionText` |
| 图片样式 | `{element}Image` | `avatarImage`, `coverImage` |
| 变体样式 | `{variant}` | `primary`, `secondary`, `outline` |
| 状态样式 | `{state}` | `disabled`, `loading`, `active` |
| 尺寸样式 | `{size}` | `small`, `medium`, `large` |

---

## 5. 导航规范

### 5.1 导航架构

```
RootNavigator (根导航)
├── TrainingStack (训练流程)
│   ├── TrainingPage
│   ├── PoseDetailPage (模态)
│   └── TrainingResultPage
├── MarketStack (市场)
│   ├── MarketPage
│   ├── PoseDetailPage
│   ├── OrderPage
│   └── ReviewPage
├── CreatorStack (创作者中心)
│   ├── CreatorDashboard
│   ├── PoseEditorPage
│   └── EarningsPage
├── ProfileStack (个人中心)
│   ├── ProfilePage
│   ├── SettingsPage
│   ├── HistoryPage
│   └── OfflinePackPage
└── BottomTabNavigator (底部标签)
    ├── 训练 (TrainingStack)
    ├── 推荐 (RecommendStack)
    ├── 市场 (MarketStack)
    ├── 创作者 (CreatorStack)
    └── 我的 (ProfileStack)
```

### 5.2 导航参数类型定义

```typescript
// src/app/navigation/types.ts
import { StackNavigationProp } from '@react-navigation/stack';
import { RouteProp } from '@react-navigation/native';

// 训练栈参数
export type TrainingStackParamList = {
  TrainingPage: undefined;
  PoseDetailPage: { poseId: string; isMarketplace?: boolean };
  TrainingResultPage: { sessionId: string; poseId: string };
};

// 市场栈参数
export type MarketStackParamList = {
  MarketPage: { category?: string };
  PoseDetailPage: { poseId: string };
  OrderPage: { orderId: string };
  ReviewPage: { poseId: string; orderId: string };
};

// 根导航参数
export type RootStackParamList = {
  Main: undefined;
  Auth: undefined;
  TrainingResult: { sessionId: string };
  Notification: { notificationId: string };
};

// 导航 Props 类型
export type TrainingPageNavigationProp = StackNavigationProp<
  TrainingStackParamList,
  'TrainingPage'
>;

export type PoseDetailPageRouteProp = RouteProp<
  TrainingStackParamList,
  'PoseDetailPage'
>;
```

---

## 6. 动画规范

### 6.1 动画技术选型

| 动画类型 | 技术方案 | 适用场景 |
|----------|----------|----------|
| 简单过渡 | `Animated` (RN 内置) | 淡入淡出、位移、缩放 |
| 复杂手势 | `React Native Reanimated 3` | 骨架覆盖层跟踪、拖拽手势 |
| 布局动画 | `LayoutAnimation` | 列表增删、展开折叠 |
| 页面转场 | `React Navigation` 内置 | 路由切换过渡 |

### 6.2 动画时长规范

| 动画类型 | 时长 | 缓动函数 |
|----------|------|----------|
| 微交互 (按钮反馈) | 150ms | `ease` |
| 组件出现/消失 | 300ms | `easeInOut` |
| 页面转场 | 350ms | `easeInOut` |
| 骨架匹配度变化 | 500ms | `easeOut` |
| 指导文字切换 | 400ms | `easeInOut` |

### 6.3 Reanimated 使用规范

```typescript
// ✅ 正确：使用 Reanimated 驱动骨架覆盖层平滑跟踪
// SkeletonOverlay.tsx
import Animated, {
  useSharedValue,
  useAnimatedStyle,
  withSpring,
} from 'react-native-reanimated';

export const SkeletonOverlay: React.FC<SkeletonOverlayProps> = ({ keypoints }) => {
  // 使用共享值存储关键点位置
  const animatedKeypoints = useSharedValue(keypoints);
  
  // 更新时使用弹簧动画平滑过渡
  useEffect(() => {
    animatedKeypoints.value = keypoints;
  }, [keypoints]);
  
  const animatedStyle = useAnimatedStyle(() => ({
    // 使用动画值驱动位置
    transform: animatedKeypoints.value.map((kp) => ({
      translateX: withSpring(kp.x, { damping: 12, stiffness: 80 }),
      translateY: withSpring(kp.y, { damping: 12, stiffness: 80 }),
    })),
  }));
  
  return <Animated.View style={[styles.container, animatedStyle]} />;
};
```

---

## 7. 响应式与适配

### 7.1 屏幕适配策略

| 适配场景 | 策略 | 实现方式 |
|----------|------|----------|
| 不同屏幕尺寸 | 比例缩放 | `react-native-responsive-screen` |
| 安全区域 | 自动适配 | `react-native-safe-area-context` |
| 横屏/竖屏 | 布局自适应 | 监听屏幕方向变化 |
| 刘海屏/挖孔屏 | 安全区域适配 | SafeAreaView + 自定义Insets |

### 7.2 尺寸缩放工具

```typescript
// src/presentation/utils/responsive.ts
import { Dimensions, PixelRatio } from 'react-native';

const { width: SCREEN_WIDTH, height: SCREEN_HEIGHT } = Dimensions.get('window');

// 设计稿基准 (iPhone 14, 390x844)
const DESIGN_WIDTH = 390;
const DESIGN_HEIGHT = 844;

// 宽度适配
export const scaleWidth = (size: number): number => {
  return PixelRatio.roundToNearestPixel((SCREEN_WIDTH / DESIGN_WIDTH) * size);
};

// 高度适配
export const scaleHeight = (size: number): number => {
  return PixelRatio.roundToNearestPixel((SCREEN_HEIGHT / DESIGN_HEIGHT) * size);
};

// 字体适配
export const scaleFont = (size: number): number => {
  const scale = Math.min(
    SCREEN_WIDTH / DESIGN_WIDTH,
    SCREEN_HEIGHT / DESIGN_HEIGHT
  );
  return PixelRatio.roundToNearestPixel(size * Math.min(scale, 1.2));
};

// 安全区域边距
import { useSafeAreaInsets } from 'react-native-safe-area-context';

export const useSafeAreaPadding = () => {
  const insets = useSafeAreaInsets();
  return {
    top: insets.top,
    bottom: insets.bottom,
    left: insets.left,
    right: insets.right,
    paddingTop: insets.top,
    paddingBottom: insets.bottom,
  };
};
```

---

## 8. 性能优化清单

| 优化项 | 实施方式 | 目标 |
|--------|----------|------|
| **扁平列表** | FlatList 替代 ScrollView | 列表渲染 60 FPS |
| **图片优化** | react-native-fast-image + 缓存 | 图片加载 < 200ms |
| **组件缓存** | React.memo + useMemo + useCallback | 减少 30% 重渲染 |
| **渲染节流** | 训练界面按帧更新 (25 FPS) | 减少 CPU 占用 |
| **避免内联样式** | StyleSheet.create 外部定义 | 减少内存分配 |
| **原生驱动动画** | Reanimated 原生驱动 | 动画 60 FPS |
| **懒加载** | 按需加载页面和组件 | 首屏加载 < 2s |
| **代码分割** | Metro 动态导入 | 减少 Bundle 大小 |

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 跨平台 UI 框架的核心规范文档，移动端架构请参考 [Mobile-App-Layer-Architecture](./Mobile-App-Layer-Architecture.md) Section 2.1（表现层）和 Section 4（UI渲染与性能优化策略），组件编码规范请参考 [TypeScript-and-RN-Code-Style](../03-ENGR/TypeScript-and-RN-Code-Style.md) Section 4.2（React组件规范）和 Section 4.3（样式规范），用户故事中的 UI 设计请参考 [User-Story-Camera-Guide](./User-Story-Camera-Guide.md) Section 4（UI/UX 设计要点）。*