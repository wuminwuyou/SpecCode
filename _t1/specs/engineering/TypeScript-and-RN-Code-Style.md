# SmartPose - 工程规范：TypeScript 与 React Native 代码风格

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Package-Structure-And-Dependencies](./Package-Structure-And-Dependencies.md) — Section 2 (包组织结构), Section 4 (模块导入规范)
- [CrossPlatform-UI-Framework](./CrossPlatform-UI-Framework.md) — Section 3 (UI 组件设计规范), Section 4 (样式系统)
- [Mobile-App-Layer-Architecture](./Mobile-App-Layer-Architecture.md) — Section 2 (模块分层详细设计), Section 7 (包结构说明)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 移动应用的 TypeScript 与 React Native 代码风格规范，确保：
- 代码风格统一，可读性强
- 类型安全，减少运行时错误
- 组件设计一致，可维护性高
- 团队协作顺畅，代码审查高效

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **严格类型** | 启用 TypeScript strict 模式，禁用 any 类型 |
| **明确命名** | 命名应自描述，见名知意 |
| **组件单一职责** | 每个组件只做一件事，保持简洁 |
| **可测试性** | 代码设计考虑测试，便于编写单元测试 |
| **一致性** | 同类型代码使用相同的模式和风格 |

---

## 2. TypeScript 规范

### 2.1 编译器配置

```json
// tsconfig.json
{
  "extends": "@tsconfig/react-native/tsconfig.json",
  "compilerOptions": {
    // 严格模式
    "strict": true,
    "noImplicitAny": true,
    "strictNullChecks": true,
    "strictFunctionTypes": true,
    "strictPropertyInitialization": true,
    "noImplicitThis": true,
    "alwaysStrict": true,
    
    // 额外检查
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "noImplicitReturns": true,
    "noFallthroughCasesInSwitch": true,
    "forceConsistentCasingInFileNames": true,
    
    // 模块解析
    "moduleResolution": "node",
    "resolveJsonModule": true,
    "isolatedModules": true,
    "esModuleInterop": true,
    "skipLibCheck": true,
    
    // 输出
    "target": "ESNext",
    "module": "ESNext",
    "lib": ["ESNext", "DOM"],
    "jsx": "react-native",
    "declaration": true,
    "declarationMap": true,
    "sourceMap": true,
    "outDir": "./dist",
    
    // 路径别名
    "baseUrl": ".",
    "paths": {
      "@app/*": ["src/app/*"],
      "@presentation/*": ["src/presentation/*"],
      "@application/*": ["src/application/*"],
      "@domain/*": ["src/domain/*"],
      "@infrastructure/*": ["src/infrastructure/*"],
      "@components/*": ["src/presentation/components/*"],
      "@pages/*": ["src/presentation/pages/*"],
      "@stores/*": ["src/application/stores/*"],
      "@usecases/*": ["src/application/usecases/*"],
      "@models/*": ["src/domain/models/*"],
      "@repositories/*": ["src/domain/repositories/*"],
      "@services/*": ["src/domain/services/*"],
      "@types/*": ["src/types/*"],
      "@config/*": ["src/config/*"]
    }
  },
  "include": ["src/**/*.ts", "src/**/*.tsx", "__tests__/**/*.ts"],
  "exclude": ["node_modules", "dist", "android", "ios", "**/*.test.ts"]
}
```

### 2.2 类型定义规范

```typescript
// ✅ 正确：使用 interface 定义对象类型
interface User {
  id: string;
  email: string;
  displayName: string;
  createdAt: Date;
  updatedAt?: Date;  // 可选属性
}

// ✅ 正确：使用 type 定义联合类型、工具类型
type UserRole = 'regular' | 'creator' | 'admin';
type ReadonlyUser = Readonly<User>;

// ✅ 正确：使用枚举定义常量集合
enum TrainingGoal {
  FAT_LOSS = 'fat_loss',
  MUSCLE_GAIN = 'muscle_gain',
  FLEXIBILITY = 'flexibility',
  REHABILITATION = 'rehabilitation',
}

// ✅ 正确：泛型约束
function getProperty<T, K extends keyof T>(obj: T, key: K): T[K] {
  return obj[key];
}

// ❌ 避免：使用 any 类型
function processData(data: any): any { ... }

// ✅ 正确：使用 unknown 代替 any
function processData(data: unknown): string {
  if (typeof data === 'string') {
    return data;
  }
  return String(data);
}

// ❌ 避免：类型断言滥用
const value = someValue as any;

// ✅ 正确：使用类型守卫
function isPose(obj: unknown): obj is Pose {
  return typeof obj === 'object' && obj !== null && 'poseId' in obj;
}
```

### 2.3 命名规范

| 类型 | 命名规范 | 示例 |
|------|----------|------|
| 文件名 | kebab-case | `training-page.tsx`, `use-training.ts` |
| 类名 | PascalCase | `StartTrainingUseCase`, `PoseRepositoryImpl` |
| 接口名 | PascalCase (I 前缀可选) | `IPoseRepository`, `IAIEngineService` |
| 类型别名 | PascalCase | `TrainingGoal`, `UserRole` |
| 枚举名 | PascalCase | `TrainingGoal`, `PoseType` |
| 枚举成员 | UPPER_SNAKE_CASE | `FAT_LOSS`, `MUSCLE_GAIN` |
| 函数/方法 | camelCase | `startTraining`, `calculateMatchScore` |
| 变量/常量 | camelCase | `matchScore`, `poseList` |
| 常量 (全局) | UPPER_SNAKE_CASE | `MAX_RETRY_COUNT`, `DEFAULT_TIMEOUT` |
| React 组件 | PascalCase | `TrainingPage`, `PoseCard` |
| Hooks | use 前缀 + camelCase | `useTraining`, `usePoseStore` |
| 私有属性 | _ 前缀 (可选) | `_interpreter`, `_cache` |

### 2.4 导入/导出规范

```typescript
// ✅ 正确：分组导入 (外部库 → 内部模块)
import React, { useState, useCallback, useMemo } from 'react';
import { View, Text, TouchableOpacity } from 'react-native';
import { useNavigation } from '@react-navigation/native';

import { Pose } from '@models/Pose';
import { useTrainingStore } from '@stores/training/trainingStore';
import { MatchIndicator } from '@components/pose/MatchIndicator';

import { styles } from './TrainingPage.styles';
import type { TrainingPageProps } from './TrainingPage.types';

// ✅ 正确：使用 type 导入类型
import type { PoseCardProps } from './components/PoseCard';

// ✅ 正确：统一导出 (index.ts)
export { TrainingPage } from './TrainingPage';
export { TrainingPageProps } from './TrainingPage.types';
export { default as styles } from './TrainingPage.styles';

// ❌ 避免：默认导出与命名导出混用
// 统一使用命名导出，保持一致性
export const TrainingPage: React.FC<TrainingPageProps> = (props) => { ... };
```

---

## 3. React Native 规范

### 3.1 组件结构规范

```typescript
// ✅ 正确：标准组件文件结构

// 1. 导入 (外部 → 内部)
import React, { useState, useEffect, useCallback, useMemo } from 'react';
import { View, Text, TouchableOpacity, ActivityIndicator } from 'react-native';
import { useNavigation } from '@react-navigation/native';

import { Pose } from '@models/Pose';
import { useTrainingStore } from '@stores/training/trainingStore';

// 2. 类型定义
import type { TrainingPageProps } from './TrainingPage.types';
import { styles } from './TrainingPage.styles';

// 3. 常量 (组件外定义)
const MAX_RETRY = 3;
const DEFAULT_TIMEOUT = 5000;

// 4. 子组件 (如需)
const LoadingState = () => (
  <View style={styles.loadingContainer}>
    <ActivityIndicator size="large" color={styles.loadingIndicator.color} />
  </View>
);

// 5. 主组件
export const TrainingPage: React.FC<TrainingPageProps> = ({
  poseId,
  onComplete,
  onError,
}) => {
  // 5.1 Hooks (useState, useContext, useReducer)
  const [isLoading, setIsLoading] = useState(false);
  const [matchScore, setMatchScore] = useState(0);
  
  // 5.2 Store/Context
  const { currentPose, startTraining, completeTraining } = useTrainingStore();
  
  // 5.3 导航
  const navigation = useNavigation();
  
  // 5.4 副作用 (useEffect)
  useEffect(() => {
    initializeTraining();
  }, [poseId]);
  
  // 5.5 回调 (useCallback)
  const handleStart = useCallback(async () => {
    try {
      setIsLoading(true);
      await startTraining(poseId);
      setIsLoading(false);
    } catch (error) {
      onError?.(error);
      setIsLoading(false);
    }
  }, [poseId, startTraining, onError]);
  
  const handleComplete = useCallback(async () => {
    const result = await completeTraining();
    onComplete?.(result);
  }, [completeTraining, onComplete]);
  
  // 5.6 计算值 (useMemo)
  const isReady = useMemo(() => !isLoading && currentPose !== null, [isLoading, currentPose]);
  
  // 5.7 渲染条件
  if (isLoading) {
    return <LoadingState />;
  }
  
  // 5.8 主渲染
  return (
    <View style={styles.container}>
      {/* 组件内容 */}
    </View>
  );
};

// 6. 导出
export default TrainingPage;
```

### 3.2 Hooks 使用规范

```typescript
// ✅ 正确：自定义 Hook 命名与职责
// src/presentation/hooks/useTraining.ts
export const useTraining = (poseId: string) => {
  const [matchScore, setMatchScore] = useState(0);
  const [isActive, setIsActive] = useState(false);
  const [error, setError] = useState<Error | null>(null);
  
  const start = useCallback(async () => {
    try {
      setIsActive(true);
      setError(null);
      // 开始训练逻辑
    } catch (err) {
      setError(err instanceof Error ? err : new Error(String(err)));
      setIsActive(false);
    }
  }, []);
  
  const pause = useCallback(() => {
    setIsActive(false);
  }, []);
  
  const resume = useCallback(() => {
    setIsActive(true);
  }, []);
  
  const reset = useCallback(() => {
    setMatchScore(0);
    setIsActive(false);
    setError(null);
  }, []);
  
  return {
    matchScore,
    isActive,
    error,
    start,
    pause,
    resume,
    reset,
    setMatchScore,
  };
};

// ✅ 正确：使用 useCallback 和 useMemo
// ❌ 避免：在渲染中创建新函数
<Button onPress={() => handlePress(pose.id)} />

// ✅ 正确：在渲染外定义回调
const handlePress = useCallback((id: string) => {
  console.log(id);
}, []);
<Button onPress={() => handlePress(pose.id)} />
```

### 3.3 样式规范

```typescript
// ✅ 正确：使用 StyleSheet.create
// TrainingPage.styles.ts
import { StyleSheet } from 'react-native';
import { colors, typography, spacing } from '@presentation/styles';

export const styles = StyleSheet.create({
  container: {
    flex: 1,
    backgroundColor: colors.background.primary,
  },
  header: {
    flexDirection: 'row',
    alignItems: 'center',
    paddingHorizontal: spacing[4],
    paddingVertical: spacing[3],
    borderBottomWidth: 1,
    borderBottomColor: colors.neutral[200],
  },
  title: {
    fontSize: typography.fontSize.lg,
    fontWeight: typography.fontWeight.bold,
    color: colors.text.primary,
    flex: 1,
  },
  content: {
    flex: 1,
    padding: spacing[4],
  },
  // 条件样式
  active: {
    backgroundColor: colors.success,
  },
  inactive: {
    backgroundColor: colors.neutral[400],
  },
  // 组合样式 (通过数组)
  button: {
    borderRadius: 8,
    paddingHorizontal: spacing[4],
    paddingVertical: spacing[3],
    alignItems: 'center',
    justifyContent: 'center',
  },
  buttonDisabled: {
    opacity: 0.5,
  },
});

// ✅ 正确：使用 style 数组组合样式
<View style={[styles.container, isActive && styles.active]} />
<TouchableOpacity style={[styles.button, disabled && styles.buttonDisabled]} />

// ❌ 避免：内联样式 (除非动态值)
<View style={{ flex: 1, backgroundColor: 'white' }} />

// ✅ 正确：动态值使用 StyleSheet 和计算
const dynamicStyle = useMemo(() => ({
  width: progress * 100 + '%',
}), [progress]);
```

### 3.4 条件渲染规范

```typescript
// ✅ 正确：使用 && 运算符 (简单条件)
{isLoading && <LoadingSpinner />}

// ✅ 正确：使用三元运算符 (else 情况)
{isReady ? <Content /> : <Fallback />}

// ✅ 正确：提前返回 (复杂条件)
if (error) {
  return <ErrorMessage error={error} />;
}
if (isLoading) {
  return <LoadingSpinner />;
}
return <Content />;

// ❌ 避免：深度嵌套条件
{isReady ? (
  <View>
    {isActive ? (
      <ActiveContent />
    ) : (
      <InactiveContent />
    )}
  </View>
) : (
  <LoadingState />
)}

// ✅ 正确：提取为独立组件
const renderContent = () => {
  if (!isReady) return <LoadingState />;
  return isActive ? <ActiveContent /> : <InactiveContent />;
};
```

---

## 4. ESLint 配置

### 4.1 ESLint 配置文件

```javascript
// .eslintrc.js
module.exports = {
  root: true,
  extends: [
    '@react-native',
    '@react-native-community',
    'eslint:recommended',
    'plugin:@typescript-eslint/recommended',
    'plugin:react-hooks/recommended',
    'plugin:import/recommended',
    'plugin:import/typescript',
    'prettier',
  ],
  parser: '@typescript-eslint/parser',
  parserOptions: {
    ecmaFeatures: {
      jsx: true,
    },
    ecmaVersion: 2022,
    sourceType: 'module',
    project: './tsconfig.json',
  },
  plugins: [
    '@typescript-eslint',
    'react',
    'react-native',
    'import',
    'prettier',
  ],
  rules: {
    // TypeScript 规则
    '@typescript-eslint/no-explicit-any': 'error',
    '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_' }],
    '@typescript-eslint/explicit-function-return-type': 'warn',
    '@typescript-eslint/consistent-type-imports': 'error',
    '@typescript-eslint/no-non-null-assertion': 'error',
    '@typescript-eslint/strict-boolean-expressions': 'warn',
    
    // React 规则
    'react-hooks/rules-of-hooks': 'error',
    'react-hooks/exhaustive-deps': 'warn',
    'react/react-in-jsx-scope': 'off',
    'react/prop-types': 'off',
    'react/self-closing-comp': 'warn',
    'react/jsx-pascal-case': 'error',
    
    // Import 规则
    'import/order': [
      'error',
      {
        groups: [
          'builtin',
          'external',
          'internal',
          ['parent', 'sibling', 'index'],
        ],
        'newlines-between': 'always',
        alphabetize: { order: 'asc', caseInsensitive: true },
      },
    ],
    'import/no-unused-modules': 'warn',
    'import/no-cycle': 'error',
    'import/no-useless-path-segments': 'warn',
    
    // 通用规则
    'no-console': 'warn',
    'no-debugger': 'error',
    'no-duplicate-imports': 'error',
    'eqeqeq': ['error', 'always'],
    'curly': ['error', 'all'],
    'prefer-const': 'error',
    'no-var': 'error',
  },
  settings: {
    'import/resolver': {
      typescript: {
        alwaysTryTypes: true,
        project: './tsconfig.json',
      },
      'babel-plugin-root-import': {
        rootPathPrefix: '@',
        rootPathSuffix: 'src',
      },
    },
  },
  overrides: [
    {
      files: ['**/*.test.ts', '**/*.test.tsx', '**/__tests__/**/*'],
      rules: {
        '@typescript-eslint/no-explicit-any': 'off',
        'import/no-unused-modules': 'off',
      },
    },
  ],
};
```

### 4.2 Prettier 配置

```javascript
// .prettierrc.js
module.exports = {
  printWidth: 100,
  tabWidth: 2,
  useTabs: false,
  semi: true,
  singleQuote: true,
  quoteProps: 'as-needed',
  jsxSingleQuote: false,
  trailingComma: 'es5',
  bracketSpacing: true,
  jsxBracketSameLine: false,
  arrowParens: 'always',
  rangeStart: 0,
  rangeEnd: Infinity,
  requirePragma: false,
  insertPragma: false,
  proseWrap: 'preserve',
  htmlWhitespaceSensitivity: 'css',
  endOfLine: 'lf',
};
```

---

## 5. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose TypeScript 与 React Native 代码风格的核心规范，包结构请参考 [Package-Structure-And-Dependencies](./Package-Structure-And-Dependencies.md) Section 2（包组织结构），UI 组件规范请参考 [CrossPlatform-UI-Framework](./CrossPlatform-UI-Framework.md) Section 3（UI 组件设计规范），模块导入规范请参考 [Package-Structure-And-Dependencies](./Package-Structure-And-Dependencies.md) Section 4（模块导入规范）。*