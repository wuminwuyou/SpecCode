# SmartPose - 工程规范：端侧 C++ 引擎编码风格

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) — Section 2.3 (骨架检测推理), Section 4 (性能优化策略)
- [Edge-AI-Inference-Engine-Selection](./Edge-AI-Inference-Engine-Selection.md) — Section 4 (引擎集成方案), Section 4.2 (Android 原生实现)
- [Zero-Copy-Video-Buffer-Constraint](./Zero-Copy-Video-Buffer-Constraint.md) — Section 3.1 (零拷贝设计约束)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 端侧原生模块中 C++ 代码的编码风格与规范，涵盖：
- C++ 代码风格与命名约定
- 内存管理与 RAII 规范
- 跨平台 (Android/iOS) 编译与适配
- JNI / Objective-C++ 桥接规范

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **现代 C++ 标准** | 使用 C++17，逐步过渡到 C++20 |
| **RAII 优先** | 通过构造函数/析构函数管理资源，避免手动 `new`/`delete` |
| **零拷贝原则** | 在推理管道中避免不必要的数据复制 |
| **跨平台兼容** | 核心逻辑平台无关，平台特定代码通过抽象层隔离 |
| **性能可观测** | 关键路径添加性能埋点，确保延迟可追踪 |

---

## 2. 命名规范

| 类型 | 命名风格 | 示例 |
|------|----------|------|
| 类名 (类型) | PascalCase | `PoseDetector`, `InferenceEngine` |
| 结构体 | PascalCase | `Keypoint`, `ModelConfig` |
| 枚举类型 | PascalCase | `DelegateType` |
| 枚举值 | UPPER_SNAKE_CASE | `DELEGATE_GPU`, `DELEGATE_CPU` |
| 函数/方法 | camelCase | `loadModel()`, `runInference()` |
| 变量 | camelCase | `keypointCount`, `inferenceTime` |
| 成员变量 | camelCase (带下划线后缀) | `modelPath_`, `interpreter_` |
| 常量/静态变量 | k 前缀 + PascalCase | `kMaxThreads`, `kDefaultTimeout` |
| 宏定义 | UPPER_SNAKE_CASE | `SMARTPOSE_LOG_TAG` |
| 头文件守卫 | 全大写 + 路径 | `SMARTPOSE_ENGINE_INFERENCE_ENGINE_H_` |

---

## 3. 代码风格

### 3.1 文件头注释

```cpp
// Copyright 2026 SmartPose. All rights reserved.
// Licensed under the Apache License 2.0.

// @file inference_engine.h
// @brief Defines the core inference engine interface for pose detection.
// @author SmartPose Team
// @date 2026-08-21
```

### 3.2 头文件结构

```cpp
// smartpose_engine.h
#ifndef SMARTPOSE_ENGINE_INFERENCE_ENGINE_H_
#define SMARTPOSE_ENGINE_INFERENCE_ENGINE_H_

#include <memory>
#include <string>
#include <vector>

// 前向声明
namespace smartpose {
class ModelLoader;
}

namespace smartpose {

// 结构体定义
struct Keypoint {
  float x;
  float y;
  float z;
  float confidence;
};

struct InferenceResult {
  std::vector<Keypoint> keypoints;
  int64_t inferenceTimeMs;
  std::string delegateUsed;
};

// 主接口类
class InferenceEngine {
 public:
  // 工厂方法
  static std::unique_ptr<InferenceEngine> create();

  virtual ~InferenceEngine() = default;

  // 核心方法
  virtual bool loadModel(const std::string& modelPath, int numThreads = 4) = 0;
  virtual bool runInference(const uint8_t* frameData, int width, int height,
                            InferenceResult* result) = 0;
  virtual void setDelegate(const std::string& delegateType) = 0;

 protected:
  InferenceEngine() = default;
};

}  // namespace smartpose

#endif  // SMARTPOSE_ENGINE_INFERENCE_ENGINE_H_
```

### 3.3 源文件结构

```cpp
// inference_engine.cc
#include "inference_engine.h"

#include <chrono>  // NOLINT

#include "tensorflow/lite/interpreter.h"
#include "tensorflow/lite/model.h"
#include "tensorflow/lite/kernels/register.h"

namespace smartpose {

// 匿名命名空间用于内部辅助类/函数
namespace {

constexpr int kDefaultNumThreads = 4;
constexpr int kMaxKeypoints = 17;

struct KeypointComparator {
  bool operator()(const Keypoint& a, const Keypoint& b) const {
    return a.confidence > b.confidence;
  }
};

}  // namespace

// 具体实现类
class InferenceEngineImpl : public InferenceEngine {
 public:
  InferenceEngineImpl();
  ~InferenceEngineImpl() override;

  bool loadModel(const std::string& modelPath, int numThreads) override;
  bool runInference(const uint8_t* frameData, int width, int height,
                    InferenceResult* result) override;
  void setDelegate(const std::string& delegateType) override;

 private:
  std::unique_ptr<tflite::Interpreter> interpreter_;
  std::unique_ptr<tflite::FlatBufferModel> model_;
  int numThreads_{kDefaultNumThreads};
  std::string delegateType_{"CPU"};
};

}  // namespace smartpose
```

### 3.4 函数与参数格式

```cpp
// ✅ 正确：清晰的参数命名与默认值
bool loadModel(const std::string& model_path, int num_threads = 4);

// ✅ 正确：输出参数使用指针，明确非空
bool runInference(const uint8_t* frame_data, int width, int height, InferenceResult* result);

// ✅ 正确：长参数列表换行对齐
bool processFrame(const uint8_t* frame_data,
                  int width,
                  int height,
                  int stride,
                  const PreprocessConfig& config,
                  std::vector<Keypoint>* output_keypoints);

// ❌ 避免：参数过多且对齐混乱
bool processFrame(const uint8_t* frame_data, int width, int height, int stride, const PreprocessConfig& config, std::vector<Keypoint>* output_keypoints);
```

---

## 4. 内存管理规范

### 4.1 RAII 与智能指针

```cpp
// ✅ 正确：使用 std::unique_ptr 管理独占资源
std::unique_ptr<tflite::Interpreter> interpreter_;
std::unique_ptr<tflite::FlatBufferModel> model_;

// ✅ 正确：使用 std::shared_ptr 管理共享资源
std::shared_ptr<InferenceEngine> engine = InferenceEngine::create();

// ✅ 正确：使用 std::make_unique / std::make_shared
auto interpreter = std::make_unique<tflite::Interpreter>();

// ✅ 正确：使用移动语义传递所有权
void setEngine(std::unique_ptr<InferenceEngine> engine) {
  engine_ = std::move(engine);
}

// ❌ 避免：裸 new/delete
InferenceEngine* engine = new InferenceEngineImpl();
delete engine;

// ❌ 避免：使用 raw pointer 管理动态数组
float* keypoints = new float[17 * 3];
delete[] keypoints;

// ✅ 正确：使用 std::vector
std::vector<float> keypoints(17 * 3);
```

### 4.2 内存池与预分配

```cpp
// 预分配缓冲区，避免运行时频繁分配
class FrameBufferPool {
 public:
  FrameBufferPool(size_t capacity, size_t frame_size)
      : capacity_(capacity), frame_size_(frame_size) {
    buffers_.reserve(capacity);
    for (size_t i = 0; i < capacity; ++i) {
      buffers_.emplace_back(frame_size, 0);
    }
  }

  uint8_t* acquire() {
    for (auto& buffer : buffers_) {
      if (!in_use_[&buffer]) {
        in_use_[&buffer] = true;
        return buffer.data();
      }
    }
    return nullptr;  // 无可用缓冲区
  }

  void release(uint8_t* buffer) {
    auto it = std::find_if(buffers_.begin(), buffers_.end(),
        [buffer](const std::vector<uint8_t>& b) {
          return b.data() == buffer;
        });
    if (it != buffers_.end()) {
      in_use_[&(*it)] = false;
    }
  }

 private:
  size_t capacity_;
  size_t frame_size_;
  std::vector<std::vector<uint8_t>> buffers_;
  std::unordered_map<std::vector<uint8_t>*, bool> in_use_;
};
```

---

## 5. 跨平台与桥接规范

### 5.1 JNI 桥接 (Android)

```cpp
// JNI 方法命名规范: Java_{package}_{class}_{method}
extern "C" JNIEXPORT jlong JNICALL
Java_com_smartpose_native_InferenceEngine_nativeCreateEngine(
    JNIEnv* env, jobject thiz) {
  auto engine = smartpose::InferenceEngine::create();
  return reinterpret_cast<jlong>(engine.release());
}

extern "C" JNIEXPORT jboolean JNICALL
Java_com_smartpose_native_InferenceEngine_nativeLoadModel(
    JNIEnv* env, jobject thiz, jlong native_handle, jstring model_path,
    jint num_threads) {
  auto* engine = reinterpret_cast<smartpose::InferenceEngine*>(native_handle);
  if (engine == nullptr) {
    return JNI_FALSE;
  }

  const char* path = env->GetStringUTFChars(model_path, nullptr);
  bool result = engine->loadModel(path, num_threads);
  env->ReleaseStringUTFChars(model_path, path);
  return result ? JNI_TRUE : JNI_FALSE;
}
```

### 5.2 Objective-C++ 桥接 (iOS)

```objectivec
// AIEngineBridge.mm (混编)
#import "AIEngineBridge.h"
#import "smartpose/inference_engine.h"

@implementation AIEngineBridge {
  std::unique_ptr<smartpose::InferenceEngine> _engine;
}

- (instancetype)init {
  self = [super init];
  if (self) {
    _engine = smartpose::InferenceEngine::create();
  }
  return self;
}

- (BOOL)loadModel:(NSString *)modelPath numThreads:(NSInteger)numThreads {
  std::string path = std::string([modelPath UTF8String]);
  return _engine->loadModel(path, (int)numThreads);
}

- (NSArray<NSDictionary *> *)runInference:(NSData *)frameData
                                    width:(NSInteger)width
                                   height:(NSInteger)height {
  smartpose::InferenceResult result;
  const uint8_t* data = (const uint8_t*)[frameData bytes];
  BOOL success = _engine->runInference(data, (int)width, (int)height, &result);

  if (!success) {
    return @[];
  }

  NSMutableArray* keypoints = [NSMutableArray array];
  for (const auto& kp : result.keypoints) {
    [keypoints addObject:@{
      @"x": @(kp.x),
      @"y": @(kp.y),
      @"z": @(kp.z),
      @"confidence": @(kp.confidence)
    }];
  }
  return keypoints;
}

@end
```

---

## 6. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 端侧 C++ 引擎编码风格的核心规范，引擎架构请参考 [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) Section 2.3（骨架检测推理），推理引擎选型请参考 [Edge-AI-Inference-Engine-Selection](./Edge-AI-Inference-Engine-Selection.md) Section 4.2（Android 原生实现）。*