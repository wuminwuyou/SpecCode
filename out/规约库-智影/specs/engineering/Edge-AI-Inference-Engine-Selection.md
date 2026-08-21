# SmartPose - 工程规范：端侧 AI 推理引擎选型

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) — Section 2.3 (骨架检测推理), Section 3 (调度与资源管理)
- [Edge-Inference-Latency-Targets](../06-NONF/Edge-Inference-Latency-Targets.md) — Section 2.1 (端到端延迟要求), Section 3.2 (推理管道延迟分解)
- [Battery-and-Thermal-Constraints](../06-NONF/Battery-and-Thermal-Constraints.md) — Section 2.1 (移动端资源约束), Section 3.1 (功耗管理)
- [Zero-Copy-Video-Buffer-Constraint](../03-ENGR/Zero-Copy-Video-Buffer-Constraint.md) — Section 3.1 (零拷贝设计约束)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 端侧 AI 推理引擎的选型标准、评估过程和最终决策，涵盖：
- 推理引擎的技术需求与约束
- 候选引擎的评估维度与对比
- 最终选型决策与理由
- 引擎集成方案与最佳实践

### 1.2 核心需求

| 需求维度 | 具体要求 | 优先级 |
|----------|----------|--------|
| **跨平台支持** | 同时支持 Android 和 iOS，API 一致 | P0 |
| **推理延迟** | GPU 加速下 < 30ms，CPU 后备 < 80ms | P0 |
| **模型格式** | 支持 TFLite 格式 (INT8/FP16) | P0 |
| **硬件加速** | 支持 GPU (OpenGL/Metal)、NPU、DSP | P0 |
| **内存占用** | 推理时 < 100MB 额外内存 | P1 |
| **模型大小** | 支持 < 15MB 的轻量模型 | P1 |
| **开发体验** | TypeScript/JavaScript API，调试友好 | P2 |
| **社区生态** | 活跃维护，文档完善 | P2 |

---

## 2. 候选引擎评估

### 2.1 候选引擎列表

| 引擎名称 | 版本 | 适用平台 | 开源协议 | 成熟度 |
|----------|------|----------|----------|--------|
| **TensorFlow Lite (TFLite)** | 2.13+ | Android/iOS | Apache 2.0 | 高 (Google 官方) |
| **ExecuTorch** | 0.1+ | Android/iOS | BSD-3 | 中 (Meta, 早期) |
| **Core ML (Apple)** | 7.0+ | iOS Only | 专有 | 高 (Apple 官方) |
| **NNAPI (Android)** | API 27+ | Android Only | AOSP | 中 (Google 官方) |
| **ONNX Runtime** | 1.16+ | Android/iOS | MIT | 中 (微软) |
| **MNN (阿里)** | 2.0+ | Android/iOS | Apache 2.0 | 中 |
| **TNN (腾讯)** | 0.3+ | Android/iOS | BSD-3 | 中低 |

### 2.2 评估维度与权重

| 评估维度 | 权重 | 说明 |
|----------|------|------|
| **推理性能** | 25% | 延迟、吞吐量、帧率稳定性 |
| **硬件加速支持** | 20% | GPU/NPU/DSP 支持广度 |
| **模型格式兼容** | 15% | TFLite 转换支持、算子覆盖 |
| **跨平台一致性** | 15% | Android/iOS API 一致性 |
| **内存与功耗** | 10% | 运行时内存占用、功耗控制 |
| **开发者体验** | 8% | 文档、调试工具、API 易用性 |
| **社区与维护** | 7% | 更新频率、Issue 响应、社区活跃度 |

### 2.3 候选引擎对比分析

#### TensorFlow Lite (TFLite)

| 评估项 | 评分 (1-10) | 说明 |
|--------|-------------|------|
| 推理性能 | 9 | GPU 延迟 < 20ms (旗舰设备)，CPU < 60ms |
| 硬件加速 | 9 | 支持 GPU、NPU (Android)、Metal (iOS) |
| 模型兼容 | 10 | TFLite 原生格式，INT8/FP16 量化支持完善 |
| 跨平台一致性 | 9 | API 高度一致，C++/Java/Obj-C 桥接 |
| 内存功耗 | 7 | 内存占用可控，功耗优化良好 |
| 开发者体验 | 9 | 文档完善，转换工具成熟 (Converter) |
| 社区维护 | 10 | Google 官方，更新频繁，社区活跃 |

**优势**：
- 与 TFLite 模型格式原生兼容，无需转换
- GPU 加速成熟稳定，支持 OpenGL ES 3.1+ 和 Metal
- 量化工具完善，支持 INT8/FP16 权重量化 
- 支持 Delegate 机制，可扩展 NPU 加速

**劣势**：
- NPU 支持依赖厂商 Delegate (如 Qualcomm SNPE)
- 某些自定义算子可能不支持 GPU Delegate

#### ExecuTorch

| 评估项 | 评分 (1-10) | 说明 |
|--------|-------------|------|
| 推理性能 | 7 | 早期版本，优化空间大 |
| 硬件加速 | 6 | 支持有限，GPU 加速仍在完善 |
| 模型兼容 | 7 | 支持 PyTorch 原生导出，TFLite 转换需额外步骤 |
| 跨平台一致性 | 7 | 设计目标跨平台，早期版本可能有差异 |
| 内存功耗 | 6 | 优化不足，内存占用偏高 |
| 开发者体验 | 5 | 文档较少，工具链不完善 |
| 社区维护 | 6 | Meta 推动，但社区活跃度低于 TFLite |

**优势**：
- PyTorch 原生生态，适合 PyTorch 训练工作流
- 轻量级设计，减少运行时开销

**劣势**：
- 早期阶段，GPU/NPU 加速不成熟
- 模型转换工具不完善，需要额外工作量

#### Core ML (Apple)

| 评估项 | 评分 (1-10) | 说明 |
|--------|-------------|------|
| 推理性能 | 9 | Apple Neural Engine (ANE) 加速优异 |
| 硬件加速 | 9 | ANE、GPU、CPU 全面优化 |
| 模型兼容 | 8 | 支持 TFLite 转换 (通过 coremltools) |
| 跨平台一致性 | 3 | iOS 仅限，无法跨平台 |
| 内存功耗 | 9 | Apple 优化，功耗控制最佳 |
| 开发者体验 | 8 | Xcode 集成良好，文档完善 |
| 社区维护 | 8 | Apple 官方维护 |

**优势**：
- iOS 设备上性能最佳，充分利用 ANE
- 功耗控制优异，适合长时间训练

**劣势**：
- **仅限 iOS**，无法跨平台，不符合核心需求
- 模型转换流程复杂

#### ONNX Runtime

| 评估项 | 评分 (1-10) | 说明 |
|--------|-------------|------|
| 推理性能 | 7 | 多后端支持，但 TFLite 专用优化稍弱 |
| 硬件加速 | 7 | 支持 GPU (通过 DirectML/CUDA)，移动端较弱 |
| 模型兼容 | 8 | 支持 ONNX 格式，TFLite 转换需额外步骤 |
| 跨平台一致性 | 8 | 支持 Android/iOS，API 一致 |
| 内存功耗 | 6 | 运行时开销较大 |
| 开发者体验 | 7 | 文档较完善，但移动端文档相对较少 |
| 社区维护 | 8 | 微软主导，社区活跃 |

**优势**：
- 多框架模型兼容 (PyTorch/TF → ONNX)
- 支持多种后端 (CPU/GPU/NPU)

**劣势**：
- 移动端优化不如 TFLite 成熟
- 内存占用偏高，不满足 <100MB 需求

#### MNN (阿里)

| 评估项 | 评分 (1-10) | 说明 |
|--------|-------------|------|
| 推理性能 | 8 | 移动端优化优秀，ARM NEON 加速 |
| 硬件加速 | 7 | 支持 Metal/OpenGL/Vulkan |
| 模型兼容 | 7 | 支持 TFLite/ONNX/Caffe 转换 |
| 跨平台一致性 | 8 | Android/iOS API 一致 |
| 内存功耗 | 7 | 优化良好 |
| 开发者体验 | 6 | 文档以中文为主，英文文档较少 |
| 社区维护 | 5 | 更新频率降低，社区活跃度下降 |

**优势**：
- 移动端优化良好
- 支持多格式转换

**劣势**：
- 国际文档不足，社区活跃度下降
- 与企业生态绑定风险

### 2.4 评估结果汇总

| 引擎 | 推理性能 | 硬件加速 | 模型兼容 | 跨平台 | 内存功耗 | 开发体验 | 社区维护 | **总分** |
|------|----------|----------|----------|--------|----------|----------|----------|----------|
| **TFLite** | 9 | 9 | 10 | 9 | 7 | 9 | 10 | **9.1** |
| ExecuTorch | 7 | 6 | 7 | 7 | 6 | 5 | 6 | 6.4 |
| Core ML | 9 | 9 | 8 | 3 | 9 | 8 | 8 | 7.3 |
| ONNX Runtime | 7 | 7 | 8 | 8 | 6 | 7 | 8 | 7.2 |
| MNN | 8 | 7 | 7 | 8 | 7 | 6 | 5 | 7.0 |

**加权总分计算公式**: `Σ(维度评分 × 维度权重)`

---

## 3. 最终选型决策

### 3.1 选型决策

**选定引擎: TensorFlow Lite (TFLite)**

### 3.2 决策理由

1. **原生模型兼容性**: TFLite 格式是训练模型的直接导出格式，无需额外转换步骤，保证模型精度无损
2. **GPU 加速成熟度**: GPU Delegate (OpenGL ES/Metal) 成熟稳定，在旗舰设备上推理延迟 < 20ms
3. **量化支持完善**: INT8 量化后模型大小减少 75%，推理加速 2-3 倍，满足离线包大小限制
4. **跨平台一致性**: Android/iOS API 高度一致，降低开发和维护成本
5. **社区活跃度高**: Google 官方维护，更新频繁，问题响应快速

### 3.3 备选方案

**备选引擎: ExecuTorch** — 保留为备选，待 ExecuTorch 1.0 发布后重新评估，作为 TFLite 的潜在替代方案。

---

## 4. 引擎集成方案

### 4.1 集成架构

```
┌─────────────────────────────────────────────────────────────────────────────────┐
│                          移动应用 (React Native)                                │
│  ┌──────────────────────────────────────────────────────────────────────────┐  │
│  │  JavaScript 层                                                          │  │
│  │  ┌──────────────────────────────────────────────────────────────────┐   │  │
│  │  │  IAIEngineBridge (接口)                                        │   │  │
│  │  │  - loadModel()                                                  │   │  │
│  │  │  - infer()                                                     │   │  │
│  │  │  - setDelegate()                                               │   │  │
│  │  └──────────────────────────────────────────────────────────────────┘   │  │
│  └──────────────────────────────────────────────────────────────────────────┘  │
│                                      │                                         │
│                                      ▼                                         │
│  ┌──────────────────────────────────────────────────────────────────────────┐  │
│  │  原生桥接层 (React Native Bridge)                                       │  │
│  │  ┌──────────────────────────────────────────────────────────────────┐   │  │
│  │  │  AIEngineBridgeModule (Android/iOS)                            │   │  │
│  │  │  - 接收 JS 调用 → 转发到原生引擎                               │   │  │
│  │  │  - 异步推理结果 → 回调 JS                                      │   │  │
│  │  └──────────────────────────────────────────────────────────────────┘   │  │
│  └──────────────────────────────────────────────────────────────────────────┘  │
│                                      │                                         │
│         ┌────────────────────────────┼────────────────────────────┐           │
│         ▼                            ▼                            ▼           │
│  ┌──────────────────┐  ┌──────────────────┐  ┌──────────────────┐           │
│  │  Android 实现     │  │  通用 C++ 核心   │  │  iOS 实现        │           │
│  │  - TFLite Java   │  │  - Interpreter   │  │  - TFLite Obj-C  │           │
│  │  - GPU Delegate  │  │  - Model Loader  │  │  - Metal Delegate│           │
│  │  - NNAPI         │  │  - Tensor 管理   │  │  - Core ML       │           │
│  │    Delegate (可选)│  │                  │  │    Delegate (可选)│           │
│  └──────────────────┘  └──────────────────┘  └──────────────────┘           │
└─────────────────────────────────────────────────────────────────────────────────┘
```

### 4.2 桥接接口定义

```typescript
// src/infrastructure/bridges/ai-engine/AIEngineBridge.types.ts
export interface ModelConfig {
  modelPath: string;          // 模型文件路径
  delegateType?: 'GPU' | 'CPU' | 'NPU' | 'AUTO';
  numThreads?: number;        // CPU 线程数，默认 4
  enableQuantization?: boolean; // 是否启用量化
}

export interface InferenceResult {
  keypoints: Keypoint[];
  confidence: number;
  inferenceTimeMs: number;    // 单帧推理延迟
  delegateUsed: string;        // 实际使用的 Delegate
}

export interface Keypoint {
  id: number;
  x: number;                  // 归一化坐标 0-1
  y: number;
  z: number;
  confidence: number;         // 0-1
}

export interface IAIEngineBridge {
  // 模型管理
  loadModel(config: ModelConfig): Promise<void>;
  unloadModel(): Promise<void>;
  isModelLoaded(): boolean;
  
  // 推理执行
  infer(frameData: ArrayBuffer, width: number, height: number): Promise<InferenceResult>;
  
  // Delegate 管理
  setDelegate(delegateType: 'GPU' | 'CPU' | 'NPU' | 'AUTO'): Promise<void>;
  getAvailableDelegates(): Promise<string[]>;
  getCurrentDelegate(): string;
  
  // 性能监控
  getLastInferenceTime(): number;
  getAverageInferenceTime(windowMs: number): number;
}
```

### 4.3 Android 原生实现 (Java/Kotlin)

```kotlin
// android/app/src/main/java/com/smartpose/AIEngineBridgeModule.kt
import org.tensorflow.lite.Interpreter
import org.tensorflow.lite.gpu.GpuDelegate
import org.tensorflow.lite.nnapi.NnApiDelegate
import java.nio.ByteBuffer
import java.nio.ByteOrder

class AIEngineBridgeModule(context: ReactApplicationContext) : ReactContextBaseJavaModule() {
    
    private var interpreter: Interpreter? = null
    private var currentDelegate: String = "CPU"
    
    override fun getName(): String = "AIEngineBridge"
    
    @ReactMethod
    fun loadModel(modelPath: String, delegateType: String, numThreads: Int, promise: Promise) {
        try {
            val options = Interpreter.Options()
            options.setNumThreads(numThreads)
            
            // 配置 Delegate
            when (delegateType) {
                "GPU" -> {
                    val gpuDelegate = GpuDelegate()
                    options.addDelegate(gpuDelegate)
                    currentDelegate = "GPU"
                }
                "NPU" -> {
                    val nnApiDelegate = NnApiDelegate()
                    options.addDelegate(nnApiDelegate)
                    currentDelegate = "NPU"
                }
                "AUTO" -> {
                    // 自动选择最优 Delegate
                    if (isGpuAvailable()) {
                        options.addDelegate(GpuDelegate())
                        currentDelegate = "GPU"
                    } else if (isNpuAvailable()) {
                        options.addDelegate(NnApiDelegate())
                        currentDelegate = "NPU"
                    } else {
                        currentDelegate = "CPU"
                    }
                }
                else -> {
                    currentDelegate = "CPU"
                }
            }
            
            // 加载模型
            val modelBuffer = loadModelFile(modelPath)
            interpreter = Interpreter(modelBuffer, options)
            
            promise.resolve(mapOf(
                "success" to true,
                "delegateUsed" to currentDelegate
            ))
        } catch (e: Exception) {
            promise.reject("LOAD_ERROR", e.message, e)
        }
    }
    
    @ReactMethod
    fun infer(frameData: ByteArray, width: Int, height: Int, promise: Promise) {
        try {
            val interpreter = interpreter ?: throw IllegalStateException("Model not loaded")
            
            // 预处理: 将 NV12 转换为 RGB Tensor
            val inputTensor = preprocessFrame(frameData, width, height)
            val outputTensor = Array(1) { Array(17) { FloatArray(3) } }
            
            // 执行推理
            val startTime = System.currentTimeMillis()
            interpreter.run(inputTensor, outputTensor)
            val inferenceTime = System.currentTimeMillis() - startTime
            
            // 解析关键点
            val keypoints = parseKeypoints(outputTensor[0])
            
            promise.resolve(mapOf(
                "keypoints" to keypoints,
                "confidence" to calculateConfidence(keypoints),
                "inferenceTimeMs" to inferenceTime,
                "delegateUsed" to currentDelegate
            ))
        } catch (e: Exception) {
            promise.reject("INFER_ERROR", e.message, e)
        }
    }
}
```

### 4.4 iOS 原生实现 (Swift/Obj-C)

```objective-c
// ios/SmartPose/AIEngineBridgeModule.m
#import <React/RCTBridgeModule.h>
#import <TensorFlowLite/TensorFlowLite.h>
#import <TensorFlowLiteMetal/MetalDelegate.h>

@interface AIEngineBridgeModule : NSObject <RCTBridgeModule>
@end

@implementation AIEngineBridgeModule {
    TFLInterpreter *_interpreter;
    NSString *_currentDelegate;
}

RCT_EXPORT_MODULE(AIEngineBridge);

RCT_EXPORT_METHOD(loadModel:(NSString *)modelPath
                  delegateType:(NSString *)delegateType
                  numThreads:(NSInteger)numThreads
                  resolver:(RCTPromiseResolveBlock)resolve
                  rejecter:(RCTPromiseRejectBlock)reject) {
    @try {
        // 配置 TFLite 选项
        TFLInterpreterOptions *options = [[TFLInterpreterOptions alloc] init];
        options.numberOfThreads = numThreads;
        
        // 配置 Delegate
        if ([delegateType isEqualToString:@"GPU"]) {
            TFLCustomMetalDelegate *metalDelegate = [[TFLCustomMetalDelegate alloc] init];
            // Metal Delegate 配置
            _currentDelegate = @"GPU";
        } else if ([delegateType isEqualToString:@"AUTO"]) {
            // 自动选择: Metal (iOS 11+) > CPU
            if (@available(iOS 11.0, *)) {
                TFLCustomMetalDelegate *metalDelegate = [[TFLCustomMetalDelegate alloc] init];
                _currentDelegate = @"GPU";
            } else {
                _currentDelegate = @"CPU";
            }
        } else {
            _currentDelegate = @"CPU";
        }
        
        // 加载模型
        NSURL *modelURL = [NSURL fileURLWithPath:modelPath];
        _interpreter = [[TFLInterpreter alloc] initWithModelPath:modelURL.path
                                                         options:options];
        [_interpreter allocateTensors];
        
        resolve(@{@"success": @YES, @"delegateUsed": _currentDelegate});
    } @catch (NSException *exception) {
        reject(@"LOAD_ERROR", exception.reason, nil);
    }
}

RCT_EXPORT_METHOD(infer:(NSData *)frameData
                  width:(NSInteger)width
                  height:(NSInteger)height
                  resolver:(RCTPromiseResolveBlock)resolve
                  rejecter:(RCTPromiseRejectBlock)reject) {
    @try {
        // 预处理: 转为 RGB Tensor
        TFLTensor *inputTensor = [_interpreter inputTensorAtIndex:0];
        NSData *inputData = [self preprocessFrame:frameData width:width height:height];
        [inputTensor copyData:inputData error:nil];
        
        // 执行推理
        CFAbsoluteTime startTime = CFAbsoluteTimeGetCurrent();
        [_interpreter invoke];
        CFAbsoluteTime inferenceTime = (CFAbsoluteTimeGetCurrent() - startTime) * 1000;
        
        // 解析输出
        TFLTensor *outputTensor = [_interpreter outputTensorAtIndex:0];
        NSData *outputData = [outputTensor data];
        NSArray *keypoints = [self parseKeypoints:outputData];
        
        resolve(@{
            @"keypoints": keypoints,
            @"confidence": @([self calculateConfidence:keypoints]),
            @"inferenceTimeMs": @(inferenceTime),
            @"delegateUsed": _currentDelegate
        });
    } @catch (NSException *exception) {
        reject(@"INFER_ERROR", exception.reason, nil);
    }
}
```

---

## 5. 模型转换与优化

### 5.1 模型转换流程

```
[训练模型 (PyTorch/TF)]
    ↓
[导出为 SavedModel / ONNX]
    ↓
[TFLite Converter]
    ├─ 量化: INT8 / FP16
    ├─ 算子融合: 优化推理图
    └─ 元数据: 添加姿势数据映射
    ↓
[TFLite 模型 (.tflite)]
    ├─ 模型文件 < 10MB
    ├─ 支持 GPU Delegate
    └─ 包含输入/输出签名
```

### 5.2 量化策略

| 量化方式 | 模型大小 | 推理速度 | 精度损失 |
|----------|----------|----------|----------|
| **FP32 (原模型)** | 30-40MB | 1x | 0% |
| **FP16** | 15-20MB | 1.5x | < 0.5% |
| **INT8 (推荐)** | 8-10MB | 2-3x | 1-2% |

### 5.3 Delegate 选择策略

| 设备条件 | 推荐 Delegate | 目标延迟 |
|----------|---------------|----------|
| 旗舰 Android (Snapdragon 8+) | GPU (OpenGL) | < 20ms |
| 旗舰 iOS (A15+) | GPU (Metal) | < 15ms |
| 中端 Android (Snapdragon 6/7) | GPU / CPU (4线程) | < 40ms |
| 中端 iOS (A12-A14) | GPU (Metal) | < 25ms |
| 低端设备/过热状态 | CPU (2线程) | < 80ms |

---

## 6. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 端侧 AI 推理引擎选型的核心规范文档，端侧 AI 架构请参考 [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) Section 2.3（骨架检测推理），性能目标依据 [Edge-Inference-Latency-Targets](../06-NONF/Edge-Inference-Latency-Targets.md) Section 2.1（端到端延迟要求），功耗约束请参考 [Battery-and-Thermal-Constraints](../06-NONF/Battery-and-Thermal-Constraints.md) Section 2.1（移动端资源约束）。*