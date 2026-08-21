# SmartPose - 架构设计：端侧AI推理管道架构

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [User-Story-Pose-Recommendation](./User-Story-Pose-Recommendation.md) — Section 3.1 (推荐因素权重模型), Section 3.2 (推荐策略分层)
- [Edge-AI-Inference-Engine-Selection](../03-ENGR/Edge-AI-Inference-Engine-Selection.md) — Section 2.1 (推理引擎选型), Section 3.2 (硬件加速方案)
- [Edge-Inference-Latency-Targets](../06-NONF/Edge-Inference-Latency-Targets.md) — Section 2.1 (端到端延迟要求), Section 3.2 (推理管道延迟分解)
- [Zero-Copy-Video-Buffer-Constraint](../03-ENGR/Zero-Copy-Video-Buffer-Constraint.md) — Section 3.1 (零拷贝设计约束), Section 4.2 (缓冲区管理)
- [Mobile-App-Layer-Architecture](./Mobile-App-Layer-Architecture.md) — Section 2.4 (AI引擎桥接接口), Section 4.2 (资源管理)
- [Data-Flow-And-State-Topology](./Data-Flow-And-State-Topology.md) — Section 3.1 (端侧数据处理流), Section 4.2 (推理状态管理)
- [Privacy-OnDevice-Camera-Policy](../05-QUAL/Privacy-OnDevice-Camera-Policy.md) — Section 3.1 (本地数据处理原则), Section 4.2 (数据不上传保证)

---

## 1. 架构概述

### 1.1 架构定位

端侧AI推理管道是SmartPose系统的技术核心，负责将摄像头采集的视频帧转换为可用于姿势匹配的骨架关键点数据。该管道在设备本地完成所有AI推理计算，确保原始视频流永不离开用户设备。

### 1.2 架构原则

| 原则 | 说明 |
|------|------|
| **数据不离设备** | 原始视频帧和中间特征数据永不传输到云端，仅上传脱敏的骨架关键点和匹配结果 |
| **延迟优先** | 端到端推理延迟必须满足实时交互要求（< 100ms），优先保证用户体验 |
| **资源感知** | 根据设备性能（CPU/GPU/NPU）、电池电量和温度动态调整推理策略 |
| **流水线并行** | 采集、预处理、推理、后处理采用流水线架构，最大化硬件利用率 |
| **模型轻量化** | 采用量化、剪枝、蒸馏等技术，在精度与性能间取得最优平衡 |

### 1.3 总体架构

```
┌─────────────────────────────────────────────────────────────────────────────────┐
│                          端侧AI推理管道 (End-to-End Pipeline)                    │
├─────────────────────────────────────────────────────────────────────────────────┤
│                                                                                 │
│  ┌──────────────┐    ┌──────────────┐    ┌──────────────┐    ┌──────────────┐  │
│  │  视频采集     │───▶│  预处理      │───▶│  骨架检测    │───▶│  后处理      │  │
│  │  (Camera)    │    │  (Preprocess)│    │  (Inference) │    │ (Postprocess)│  │
│  └──────────────┘    └──────────────┘    └──────────────┘    └──────────────┘  │
│        │                    │                    │                    │         │
│        ▼                    ▼                    ▼                    ▼         │
│  ┌──────────────┐    ┌──────────────┐    ┌──────────────┐    ┌──────────────┐  │
│  │  零拷贝缓冲   │    │  图像格式转换  │    │  TFLite     │    │  关键点解析   │  │
│  │  环形缓冲区   │    │  尺寸归一化   │    │  GPU/NPU    │    │  置信度过滤   │  │
│  │  帧率控制    │    │  数据增强    │    │  模型执行   │    │  平滑滤波    │  │
│  └──────────────┘    └──────────────┘    └──────────────┘    └──────────────┘  │
│                                                                                 │
├─────────────────────────────────────────────────────────────────────────────────┤
│                          调度与资源管理层                                         │
│  ┌──────────────────────────────────────────────────────────────────────────┐   │
│  │  帧调度器 (Frame Scheduler)  │  模型管理器 (Model Manager)              │   │
│  │  - 帧丢弃策略               │  - 模型加载/卸载                         │   │
│  │  - 推理频率控制             │  - 模型版本管理                          │   │
│  │  - 负载均衡                │  - 内存池管理                            │   │
│  └──────────────────────────────────────────────────────────────────────────┘   │
├─────────────────────────────────────────────────────────────────────────────────┤
│                          硬件加速层                                               │
│  ┌──────────────────────────────────────────────────────────────────────────┐   │
│  │  CPU (ARM NEON)  │  GPU (OpenGL ES / Metal)  │  NPU (AI Accelerator)   │   │
│  └──────────────────────────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────────────────────────┘
```

---

## 2. 管道阶段详细设计

### 2.1 阶段一：视频采集 (Video Capture)

| 属性 | 设计决策 |
|------|----------|
| **输入** | 摄像头硬件（前置/后置） |
| **输出** | NV12 / YUV_420_888 格式视频帧 |
| **目标分辨率** | 默认 720p (1280×720)，自适应 480p (640×480) |
| **目标帧率** | ≥ 25 FPS（正常模式），可降至 15 FPS（低功耗模式） |
| **缓冲策略** | 环形缓冲区（Ring Buffer），容量 3 帧 |

**核心设计要点**：

- **零拷贝采集**：摄像头帧数据直接写入GPU可访问的内存区域，避免CPU拷贝开销（Zero-Copy-Video-Buffer-Constraint Section 3.1）
- **帧率自适应**：根据设备性能和温度动态调整采集帧率，平衡功耗与体验
- **分辨率自适应**：在低端设备或过热状态下自动降分辨率到 480p（AC-14, User-Story-Camera-Guide Section 2.2）

**接口定义**：

```typescript
interface IVideoCapture {
  start(config: CameraConfig): Promise<void>;
  stop(): Promise<void>;
  getNextFrame(): Promise<VideoFrame>;  // 阻塞式获取
  setFrameListener(listener: (frame: VideoFrame) => void): void;  // 异步回调
  getCurrentFPS(): number;
  setTargetFPS(fps: number): void;
}
```

### 2.2 阶段二：预处理 (Preprocessing)

| 属性 | 设计决策 |
|------|----------|
| **输入** | NV12/YUV 视频帧 |
| **输出** | 标准化 Tensor (1×3×H×W，float32/uint8) |
| **处理流水线** | 格式转换 → 尺寸缩放 → 归一化 → 通道重排 |
| **目标延迟** | < 10ms（在 GPU/NPU 上加速） |

**处理流水线详细步骤**：

```
[NV12帧]
    ↓
[颜色空间转换] YUV → RGB (使用 GPU Shader 或 NEON 加速)
    ↓
[尺寸缩放] 720p → 模型输入尺寸 (如 256×256 或 384×384)
    ↓
[归一化] 像素值归一化到 [-1, 1] 或 [0, 1] (取决于模型)
    ↓
[通道重排] HWC → CHW (满足模型输入格式)
    ↓
[标准化Tensor] 输出到 GPU 显存（避免 CPU 回读）
```

**设计约束**：

- 预处理全部在 GPU/NPU 上完成，避免 CPU 参与（Zero-Copy-Video-Buffer-Constraint Section 4.1）
- 批处理大小固定为 1（实时推理场景）
- 支持动态输入尺寸（模型支持多尺寸输入时）

### 2.3 阶段三：骨架检测推理 (Inference)

| 属性 | 设计决策 |
|------|----------|
| **输入** | 标准化 Tensor (1×3×H×W) |
| **输出** | 17 个关键点的热力图或回归坐标 + 置信度 |
| **模型架构** | 轻量级姿态估计模型（MobileNetV3 + Lite-HRNet 或 BlazePose） |
| **量化方式** | INT8 量化（TFLite）或 FP16（GPU） |
| **目标延迟** | < 50ms（P95, Edge-Inference-Latency-Targets Section 2.1） |

**模型选型约束**：

| 约束项 | 目标值 | 说明 |
|--------|--------|------|
| 模型大小 | < 10MB | 便于离线包分发 |
| 推理延迟（GPU） | < 30ms | 旗舰设备 |
| 推理延迟（CPU） | < 80ms | 中低端设备 |
| 关键点精度（PCKh@0.5） | ≥ 85% | 基础精度要求 |
| 模型格式 | TFLite | 跨平台兼容性 |

**推理引擎选择**：

根据设备能力动态选择推理后端（Edge-AI-Inference-Engine-Selection Section 3.2）：

| 设备能力 | 推理后端 | 预期延迟 |
|----------|----------|----------|
| 支持 NPU / AI 加速器 | TFLite Delegate (NPU) | < 20ms |
| 支持 GPU (OpenGL/Metal) | TFLite Delegate (GPU) | < 30ms |
| 仅 CPU (ARM NEON) | TFLite (CPU, 多线程) | < 80ms |
| 低端设备（降级模式） | TFLite (CPU, 单线程, 更低分辨率) | < 100ms |

**推理执行流程**：

```typescript
class PoseInferenceEngine {
  async infer(frame: PreprocessedTensor): Promise<PoseResult> {
    // 1. 检查当前设备能力和模型加载状态
    const delegate = this.selectOptimalDelegate();
    
    // 2. 执行推理（GPU/NPU 异步执行）
    const output = await this.interpreter.runAsync(frame, delegate);
    
    // 3. 解析输出张量
    const keypoints = this.parseKeypoints(output);
    
    // 4. 应用置信度阈值过滤（默认 0.5）
    const filtered = keypoints.filter(kp => kp.confidence >= 0.5);
    
    // 5. 返回结果（附带推理延迟元数据）
    return {
      keypoints: filtered,
      inferenceLatencyMs: this.getLastLatency(),
      delegateType: delegate.type
    };
  }
}
```

### 2.4 阶段四：后处理 (Postprocessing)

| 属性 | 设计决策 |
|------|----------|
| **输入** | 模型原始输出（热力图/回归坐标） |
| **输出** | 17 个关键点的归一化坐标 (x, y) + 置信度 |
| **处理内容** | 关键点解析 → 置信度过滤 → 平滑滤波 → 骨架连线生成 |
| **目标延迟** | < 5ms（CPU 处理） |

**后处理流水线**：

```
[模型原始输出]
    ↓
[关键点解析] 从热力图提取峰值坐标 / 回归坐标反归一化
    ↓
[置信度过滤] 移除置信度 < 0.5 的关键点（标记为不可见）
    ↓
[平滑滤波] 一阶低通滤波 / 卡尔曼滤波（减少帧间抖动）
    ↓
[骨架连线生成] 根据预定义连接关系生成骨架连线
    ↓
[输出] { keypoints: Keypoint[], connections: Connection[] }
```

**平滑滤波设计**：

采用一阶低通滤波（指数移动平均）减少帧间抖动：

```
smoothed_kp[t] = α × raw_kp[t] + (1 - α) × smoothed_kp[t-1]
```

其中 α = 0.3（快速响应）~ 0.7（高平滑），根据用户动作速度动态调整。

---

## 3. 调度与资源管理

### 3.1 帧调度策略

| 策略 | 触发条件 | 行为 |
|------|----------|------|
| **正常模式** | 设备温度 < 40°C，电量 > 30% | 全帧率推理（≥ 25 FPS） |
| **省电模式** | 电量 < 30% 或用户开启省电 | 降低帧率到 15 FPS，降低分辨率到 480p |
| **过热保护** | 设备温度 > 42°C | 降低帧率到 10 FPS，暂停非关键推理 |
| **性能模式** | 设备充电且温度正常 | 全帧率 + 高分辨率推理 |

### 3.2 模型生命周期管理

```
┌─────────────────────────────────────────────────────────────────┐
│                     模型生命周期状态机                          │
├─────────────────────────────────────────────────────────────────┤
│                                                                 │
│    [未加载] ──(loadModel)──▶ [加载中] ──(加载完成)──▶ [就绪]  │
│                                    │              │            │
│                                    ▼              ▼            │
│                              (加载失败)   [推理中] ──(unload)─▶│
│                                    │              │            │
│                                    ▼              ▼            │
│                               [错误]      [已卸载] ◀──────────┘│
│                                                                 │
└─────────────────────────────────────────────────────────────────┘
```

**模型缓存策略**：

- 当前正在使用的姿势模型：常驻内存（优先级最高）
- 最近使用过的 2 个模型：缓存（LRU，保留在内存中）
- 其他模型：按需加载，加载完成后缓存到文件系统

### 3.3 内存管理

| 内存区域 | 大小估算 | 管理策略 |
|----------|----------|----------|
| 视频帧缓冲区 | ~3 × 3MB = 9MB | 环形缓冲区，帧处理完即释放 |
| 预处理Tensor | ~3MB (384×384×3) | GPU 显存常驻，复用 |
| 模型权重 | ~10MB/模型 | LRU 缓存，最多 3 个模型 |
| 推理中间激活 | ~5-15MB | 推理引擎内部管理，推理完成后释放 |

**总内存预算**：< 100MB（独立于应用 UI 内存）

---

## 4. 性能优化策略

### 4.1 流水线并行

```
[帧 N 采集] ──┐
               ├──▶ [帧 N 预处理] ──┐
[帧 N+1 采集] ──┘                    ├──▶ [帧 N 推理]
                                    │
[帧 N 推理] ────────────────────────┘
```

将采集、预处理、推理三个阶段流水线化，实现帧级别的并行处理，最大化硬件利用率。

### 4.2 推理频率控制

- **每帧推理**：高性能设备（GPU/NPU），延迟 < 30ms
- **每 2 帧推理**：中端设备，延迟 30-60ms
- **每 3 帧推理**：低端设备/过热状态，延迟 60-100ms

推理频率降低时，通过插值或卡尔曼预测补偿中间帧的骨架位置，保持视觉连续性。

### 4.3 模型量化与优化

| 优化技术 | 应用场景 | 效果 |
|----------|----------|------|
| INT8 量化 | 所有设备（TFLite 默认） | 模型大小减少 75%，推理加速 2-3x |
| FP16 量化 | GPU 推理 | 模型大小减少 50%，推理加速 1.5-2x |
| 权重剪枝 | 模型压缩阶段 | 模型大小减少 20-30% |
| 算子融合 | 推理图优化 | 推理加速 10-20% |

### 4.4 推理结果缓存

对连续 3 帧内相同的姿势（匹配度 > 95%），直接复用上一帧的推理结果，节省算力。

---

## 5. 与移动应用层集成

### 5.1 桥接接口

```typescript
// 端侧AI推理引擎桥接接口（与 Mobile-App-Layer-Architecture Section 2.4 对齐）
interface IAIEngineBridge {
  // 模型管理
  loadModel(modelPath: string, config: ModelConfig): Promise<void>;
  unloadModel(): Promise<void>;
  isModelLoaded(): boolean;
  getLoadedModelInfo(): ModelInfo;
  
  // 推理执行
  infer(frame: VideoFrame): Promise<InferenceResult>;
  inferBatch(frames: VideoFrame[]): Promise<InferenceResult[]>;
  
  // 性能监控
  getInferenceLatency(): number;  // 最近一次推理延迟 (ms)
  getAverageLatency(windowMs: number): number;
  getThroughput(): number;  // FPS
  
  // 硬件配置
  setDelegate(delegateType: 'GPU' | 'CPU' | 'NPU'): Promise<void>;
  getAvailableDelegates(): DelegateInfo[];
  getOptimalDelegate(): DelegateInfo;
  
  // 资源管理
  getMemoryUsage(): MemoryUsage;
  warmup(): Promise<void>;  // 预热推理
}
```

### 5.2 数据流集成

```
┌─────────────────────────────────────────────────────────────────┐
│  移动应用层 (Mobile App)                                       │
│  ┌───────────────────────────────────────────────────────────┐ │
│  │  TrainingPage                                            │ │
│  │    ├─ startTraining()                                    │ │
│  │    │    ├─ 调用 IAIEngineBridge.loadModel()             │ │
│  │    │    └─ 调用 ICameraBridge.startCamera()             │ │
│  │    ├─ onFrameReceived(frame)                            │ │
│  │    │    ├─ 调用 IAIEngineBridge.infer(frame)           │ │
│  │    │    └─ 返回 InferenceResult                         │ │
│  │    └─ onInferenceResult(result)                         │ │
│  │         ├─ 更新骨架覆盖层 (SkeletonOverlay)             │ │
│  │         ├─ 计算匹配度 (CalculateMatchUseCase)           │ │
│  │         └─ 更新 UI (MatchIndicator, GuidanceText)       │ │
│  └───────────────────────────────────────────────────────────┘ │
├─────────────────────────────────────────────────────────────────┤
│  端侧AI推理管道 (Edge AI Pipeline)                             │
│  ┌───────────────────────────────────────────────────────────┐ │
│  │  IAIEngineBridge 实现                                    │ │
│  │    ├─ VideoCapture (采集)                               │ │
│  │    ├─ Preprocessor (预处理)                             │ │
│  │    ├─ TFLite Interpreter (推理)                         │ │
│  │    └─ Postprocessor (后处理)                            │ │
│  └───────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────┘
```

---

## 6. 错误处理与降级策略

| 错误类型 | 处理策略 | 用户感知 |
|----------|----------|----------|
| 模型加载失败 | 重试 3 次 → 提示"姿势包损坏，请重新下载" | 错误提示 + 引导重下载 |
| 推理超时 (> 100ms) | 降低分辨率/帧率 → 继续推理 | 可能看到画质下降 |
| GPU 内存不足 | 回退到 CPU 推理 | 推理延迟可能增加 |
| 设备过热 | 自动降频（降低帧率+分辨率） | 训练体验降级提示 |
| 推理引擎崩溃 | 自动重启引擎 → 恢复推理 | 短暂卡顿（< 500ms） |

---

## 7. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 端侧 AI 推理管道的核心架构设计文档，技术选型请参考 [Edge-AI-Inference-Engine-Selection](../03-ENGR/Edge-AI-Inference-Engine-Selection.md) Section 2.1（推理引擎选型）和 Section 3.2（硬件加速方案），性能目标依据 [Edge-Inference-Latency-Targets](../06-NONF/Edge-Inference-Latency-Targets.md) Section 2.1（端到端延迟要求）和 Section 3.2（推理管道延迟分解），零拷贝设计约束请参考 [Zero-Copy-Video-Buffer-Constraint](../03-ENGR/Zero-Copy-Video-Buffer-Constraint.md) Section 3.1（零拷贝设计约束），移动端集成接口请参考 [Mobile-App-Layer-Architecture](./Mobile-App-Layer-Architecture.md) Section 2.4（AI引擎桥接接口）。*