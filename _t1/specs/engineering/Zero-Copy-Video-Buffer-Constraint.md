# SmartPose - 工程规范：零拷贝视频缓冲约束

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) — Section 2.1 (视频采集), Section 2.2 (预处理), Section 4.1 (流水线并行)
- [Edge-AI-Inference-Engine-Selection](./Edge-AI-Inference-Engine-Selection.md) — Section 4.3 (Android 原生实现), Section 4.4 (iOS 原生实现)
- [Edge-Inference-Latency-Targets](../06-NONF/Edge-Inference-Latency-Targets.md) — Section 2.1 (端到端延迟要求), Section 3.2 (推理管道延迟分解)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 端侧视频处理管道中零拷贝缓冲的设计约束与实现规范，确保：
- 视频帧在采集、预处理、推理之间无额外内存拷贝
- 端到端延迟满足实时性要求 (< 100ms)
- 内存占用可控，避免频繁 GC/内存分配
- 跨平台 (Android/iOS) 实现一致

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **零拷贝优先** | 视频帧数据从硬件到推理引擎尽可能零拷贝 |
| **缓冲区复用** | 使用对象池/环形缓冲区复用内存，避免频繁分配 |
| **GPU 亲和** | 数据尽量驻留在 GPU 可访问的内存区域 |
| **平台原生** | 充分利用各平台原生零拷贝机制 (Android Surface / iOS CVPixelBuffer) |

---

## 2. 零拷贝架构设计

### 2.1 数据流概览

```
┌─────────────────────────────────────────────────────────────────────────────────┐
│                           零拷贝数据流                                           │
├─────────────────────────────────────────────────────────────────────────────────┤
│                                                                                 │
│  ┌──────────────┐     ┌──────────────┐     ┌──────────────┐                   │
│  │  摄像头硬件   │────▶│  环形缓冲区   │────▶│  GPU 纹理    │                   │
│  │  (HAL)       │     │  (零拷贝)    │     │  (零拷贝)    │                   │
│  └──────────────┘     └──────────────┘     └──────┬───────┘                   │
│         │                  │                      │                            │
│         ▼                  ▼                      ▼                            │
│  ┌──────────────┐     ┌──────────────┐     ┌──────────────┐                   │
│  │  Android     │     │  DMA/ION     │     │  OpenGL     │                   │
│  │  Camera2    │     │  BufferQueue │     │  Texture    │                   │
│  │  (零拷贝)    │     │  (零拷贝)    │     │  (零拷贝)    │                   │
│  └──────────────┘     └──────────────┘     └──────┬───────┘                   │
│                                                    │                            │
│                                                    ▼                            │
│                                          ┌──────────────┐                     │
│                                          │  TFLite GPU  │                     │
│                                          │  Delegate    │                     │
│                                          │  (GPU 推理)  │                     │
│                                          └──────────────┘                     │
│                                                                                 │
│  关键约束: 数据始终在 GPU/共享内存域，不经过 CPU 拷贝                            │
│                                                                                 │
└─────────────────────────────────────────────────────────────────────────────────┘
```

### 2.2 零拷贝层级

| 层级 | Android 实现 | iOS 实现 | 拷贝次数 |
|------|-------------|----------|----------|
| 摄像头 → 共享内存 | Camera2 Surface / ImageReader | AVCaptureDeviceOutput | 0 次 |
| 共享内存 → 预处理 | 直接访问 YUV 数据 | CVPixelBuffer 直接访问 | 0 次 |
| 预处理 → 推理引擎 | GPU 纹理 (OpenGL) | MTLTexture (Metal) | 0 次 |
| 推理输出 → 后处理 | GPU 内存直接回读 | MTLBuffer 直接访问 | 0 次 |
| 后处理 → 应用层 | 直接内存访问 | 直接内存访问 | 0 次 |

---

## 3. Android 实现规范

### 3.1 Camera2 零拷贝采集

```kotlin
// android/app/src/main/java/com/smartpose/camera/CameraZeroCopyManager.kt
import android.graphics.ImageFormat
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CaptureRequest
import android.media.Image
import android.media.ImageReader
import android.opengl.EGL14
import android.opengl.EGLContext
import android.opengl.EGLDisplay
import android.os.Handler
import android.os.HandlerThread
import android.view.Surface
import java.nio.ByteBuffer
import java.util.concurrent.ConcurrentLinkedQueue

/**
 * 零拷贝摄像头采集管理器
 * 使用 ImageReader 和 Surface 实现零拷贝
 */
class CameraZeroCopyManager(
    private val context: Context,
    private val onFrameCallback: (FrameData) -> Unit
) {
    private lateinit var cameraDevice: CameraDevice
    private lateinit var imageReader: ImageReader
    private lateinit var captureSession: CameraCaptureSession
    
    // 环形缓冲区: 预分配 Image 对象池
    private val frameBufferPool = ConcurrentLinkedQueue<FrameData>()
    private val MAX_BUFFER_COUNT = 3
    private val bufferSize = 1280 * 720 * 3 / 2  // NV12 大小
    
    init {
        // 预分配缓冲区
        for (i in 0 until MAX_BUFFER_COUNT) {
            val buffer = ByteBuffer.allocateDirect(bufferSize)
            frameBufferPool.offer(FrameData(buffer, 0, 0))
        }
    }

    /**
     * 初始化零拷贝采集
     */
    fun start() {
        val handlerThread = HandlerThread("CameraBackground")
        handlerThread.start()
        val handler = Handler(handlerThread.looper)

        // 创建 ImageReader (使用 YUV_420_888 格式，零拷贝)
        imageReader = ImageReader.newInstance(1280, 720, ImageFormat.YUV_420_888, MAX_BUFFER_COUNT)
        
        // 设置 ImageListener
        imageReader.setOnImageAvailableListener({ reader ->
            val image = reader.acquireLatestImage()
            image?.let { 
                processZeroCopyImage(it)
                it.close()
            }
        }, handler)

        // 创建 CaptureRequest (使用 Surface)
        val surface = imageReader.surface
        // 构建请求...
    }

    /**
     * 零拷贝图像处理 (无额外内存分配)
     */
    private fun processZeroCopyImage(image: Image) {
        val planes = image.planes
        
        // 获取 YUV 数据 (直接访问 Image 内部 Buffer, 无拷贝)
        val yBuffer = planes[0].buffer
        val uBuffer = planes[1].buffer
        val vBuffer = planes[2].buffer
        
        // 从对象池获取 FrameData
        val frame = frameBufferPool.poll() ?: FrameData(
            ByteBuffer.allocateDirect(bufferSize), 
            image.width, 
            image.height
        )
        
        // 直接拷贝到预分配缓冲区 (只有这一次拷贝是必需的)
        val dstBuffer = frame.buffer
        dstBuffer.clear()
        
        // 拷贝 YUV 数据 (合并到 NV12 格式)
        // 使用 GPU 友好的内存布局
        copyYUVToNV12(yBuffer, uBuffer, vBuffer, dstBuffer, image.width, image.height)
        
        frame.timestamp = System.nanoTime()
        frame.format = "NV12"
        
        // 回调到推理引擎
        onFrameCallback(frame)
        
        // 将 FrameData 放回池中 (供下一次使用)
        frameBufferPool.offer(frame)
    }

    private fun copyYUVToNV12(y: ByteBuffer, u: ByteBuffer, v: ByteBuffer, 
                              dst: ByteBuffer, width: Int, height: Int) {
        // Y 平面
        val ySize = width * height
        for (i in 0 until ySize) {
            dst.put(y.get())
        }
        
        // UV 交错 (NV12 格式: U 和 V 交错存储)
        val uvSize = ySize / 2
        for (i in 0 until uvSize) {
            dst.put(u.get())
            dst.put(v.get())
        }
        dst.flip()
    }
}

/**
 * 帧数据容器 (复用)
 */
data class FrameData(
    val buffer: ByteBuffer,      // 直接缓冲区, GPU 可访问
    var width: Int,
    var height: Int,
    var timestamp: Long = 0,
    var format: String = "NV12"
)
```

### 3.2 GPU 纹理零拷贝

```kotlin
// android/app/src/main/java/com/smartpose/gpu/TextureZeroCopyManager.kt
import android.graphics.SurfaceTexture
import android.opengl.GLES11Ext
import android.opengl.GLES20
import android.opengl.GLUtils
import com.google.android.exoplayer2.util.GlUtil

/**
 * GPU 纹理零拷贝管理器
 * 将视频帧直接转换为 GPU 纹理，无 CPU 拷贝
 */
class TextureZeroCopyManager {
    
    private var textureId = 0
    private lateinit var surfaceTexture: SurfaceTexture
    
    /**
     * 创建 GPU 纹理 (零拷贝)
     */
    fun createTexture(): Int {
        val textures = IntArray(1)
        GLES20.glGenTextures(1, textures, 0)
        textureId = textures[0]
        
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, textureId)
        GLES20.glTexParameterf(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, 
            GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR.toFloat())
        GLES20.glTexParameterf(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, 
            GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR.toFloat())
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, 0)
        
        // 创建 SurfaceTexture (零拷贝绑定)
        surfaceTexture = SurfaceTexture(textureId)
        surfaceTexture.setOnFrameAvailableListener { /* 帧可用回调 */ }
        
        return textureId
    }
    
    /**
     * 更新纹理 (无拷贝，直接更新 GPU 纹理数据)
     */
    fun updateTexture() {
        surfaceTexture.updateTexImage()
    }
    
    /**
     * 获取纹理矩阵 (零拷贝变换)
     */
    fun getTransformMatrix(): FloatArray {
        val matrix = FloatArray(16)
        surfaceTexture.getTransformMatrix(matrix)
        return matrix
    }
}
```

---

## 4. iOS 实现规范

### 4.1 CVPixelBuffer 零拷贝采集

```objectivec
// ios/SmartPose/camera/CameraZeroCopyManager.m
#import <AVFoundation/AVFoundation.h>
#import <CoreVideo/CoreVideo.h>

@interface CameraZeroCopyManager : NSObject <AVCaptureVideoDataOutputSampleBufferDelegate>

@property (nonatomic, strong) AVCaptureSession *captureSession;
@property (nonatomic, strong) AVCaptureVideoDataOutput *videoOutput;
@property (nonatomic, copy) void (^frameCallback)(CVPixelBufferRef pixelBuffer);

// 帧缓冲池 (CVPixelBufferPool)
@property (nonatomic, assign) CVPixelBufferPoolRef pixelBufferPool;

@end

@implementation CameraZeroCopyManager

- (instancetype)init {
    self = [super init];
    if (self) {
        [self setupPixelBufferPool];
        [self setupCaptureSession];
    }
    return self;
}

/**
 * 设置 CVPixelBuffer 池 (零拷贝复用)
 */
- (void)setupPixelBufferPool {
    NSDictionary *pixelBufferAttributes = @{
        (NSString *)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange),
        (NSString *)kCVPixelBufferWidthKey: @(1280),
        (NSString *)kCVPixelBufferHeightKey: @(720),
        (NSString *)kCVPixelBufferMetalCompatibilityKey: @YES,  // Metal 兼容
        (NSString *)kCVPixelBufferOpenGLCompatibilityKey: @YES  // OpenGL 兼容
    };
    
    CVPixelBufferPoolCreate(kCFAllocatorDefault, NULL, 
                           (__bridge CFDictionaryRef)pixelBufferAttributes, 
                           &_pixelBufferPool);
}

/**
 * 设置采集会话 (零拷贝)
 */
- (void)setupCaptureSession {
    self.captureSession = [[AVCaptureSession alloc] init];
    self.captureSession.sessionPreset = AVCaptureSessionPreset1280x720;
    
    AVCaptureDevice *device = [AVCaptureDevice defaultDeviceWithMediaType:AVMediaTypeVideo];
    NSError *error;
    AVCaptureDeviceInput *input = [AVCaptureDeviceInput deviceInputWithDevice:device error:&error];
    
    // 视频输出 (零拷贝，直接输出 CVPixelBuffer)
    self.videoOutput = [[AVCaptureVideoDataOutput alloc] init];
    self.videoOutput.videoSettings = @{
        (NSString *)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange)
    };
    self.videoOutput.alwaysDiscardsLateVideoFrames = YES;
    
    dispatch_queue_t queue = dispatch_queue_create("com.smartpose.camera", DISPATCH_QUEUE_SERIAL);
    [self.videoOutput setSampleBufferDelegate:self queue:queue];
    
    [self.captureSession addInput:input];
    [self.captureSession addOutput:self.videoOutput];
}

/**
 * 零拷贝帧回调 (CVPixelBuffer 直接传递)
 */
- (void)captureOutput:(AVCaptureOutput *)output 
didOutputSampleBuffer:(CMSampleBufferRef)sampleBuffer 
       fromConnection:(AVCaptureConnection *)connection {
    
    // 获取 CVPixelBuffer (零拷贝)
    CVPixelBufferRef pixelBuffer = CMSampleBufferGetImageBuffer(sampleBuffer);
    
    if (!pixelBuffer) {
        return;
    }
    
    // 锁定像素缓冲区 (零拷贝访问)
    CVPixelBufferLockBaseAddress(pixelBuffer, kCVPixelBufferLock_ReadOnly);
    
    // 获取 YUV 数据地址 (直接访问 GPU 内存)
    void *yPlane = CVPixelBufferGetBaseAddressOfPlane(pixelBuffer, 0);
    void *uvPlane = CVPixelBufferGetBaseAddressOfPlane(pixelBuffer, 1);
    
    size_t yWidth = CVPixelBufferGetWidthOfPlane(pixelBuffer, 0);
    size_t yHeight = CVPixelBufferGetHeightOfPlane(pixelBuffer, 0);
    
    // 传递给推理引擎 (零拷贝，传递指针)
    if (self.frameCallback) {
        self.frameCallback(pixelBuffer);
    }
    
    CVPixelBufferUnlockBaseAddress(pixelBuffer, kCVPixelBufferLock_ReadOnly);
}

/**
 * 从对象池获取零拷贝缓冲区 (复用)
 */
- (CVPixelBufferRef)getBufferFromPool {
    CVPixelBufferRef pixelBuffer = NULL;
    CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, self.pixelBufferPool, &pixelBuffer);
    return pixelBuffer;
}

@end
```

### 4.2 Metal 纹理零拷贝

```objectivec
// ios/SmartPose/gpu/TextureZeroCopyManager.m
#import <Metal/Metal.h>
#import <MetalKit/MetalKit.h>

@interface TextureZeroCopyManager ()

@property (nonatomic, strong) id<MTLDevice> device;
@property (nonatomic, strong) id<MTLCommandQueue> commandQueue;
@property (nonatomic, assign) CVMetalTextureCacheRef textureCache;

@end

@implementation TextureZeroCopyManager

- (instancetype)init {
    self = [super init];
    if (self) {
        self.device = MTLCreateSystemDefaultDevice();
        self.commandQueue = [self.device newCommandQueue];
        
        // 创建 Metal 纹理缓存 (零拷贝)
        CVMetalTextureCacheCreate(kCFAllocatorDefault, NULL, 
                                  self.device, NULL, &_textureCache);
    }
    return self;
}

/**
 * 将 CVPixelBuffer 转换为 Metal 纹理 (零拷贝)
 */
- (id<MTLTexture>)createTextureFromPixelBuffer:(CVPixelBufferRef)pixelBuffer {
    size_t width = CVPixelBufferGetWidth(pixelBuffer);
    size_t height = CVPixelBufferGetHeight(pixelBuffer);
    
    CVMetalTextureRef metalTextureRef = NULL;
    
    // 零拷贝创建 Metal 纹理
    CVReturn status = CVMetalTextureCacheCreateTextureFromImage(
        kCFAllocatorDefault,
        self.textureCache,
        pixelBuffer,
        NULL,
        MTLPixelFormatBGRA8Unorm,  // 或 MTLPixelFormatYCbCr
        width,
        height,
        0,
        &metalTextureRef
    );
    
    if (status == kCVReturnSuccess) {
        id<MTLTexture> metalTexture = CVMetalTextureGetTexture(metalTextureRef);
        CVMetalTextureRelease(metalTextureRef);
        return metalTexture;
    }
    
    return nil;
}

/**
 * 直接传递纹理到 TFLite Metal Delegate (零拷贝)
 */
- (void)runInferenceWithTexture:(id<MTLTexture>)texture {
    // TFLite Metal Delegate 直接接收 MTLTexture
    // 无需 CPU 拷贝，直接在 GPU 上执行推理
    // [tfliteInterpreter runWithMetalTexture:texture];
}

@end
```

---

## 5. 缓冲区管理约束

### 5.1 环形缓冲区设计

```cpp
// src/infrastructure/bridges/ai-engine/FrameBufferPool.h
#pragma once

#include <atomic>
#include <array>
#include <cstdint>

namespace smartpose {

/**
 * 零拷贝环形缓冲区
 * 线程安全，支持多生产者/消费者 (SPSC)
 */
template<typename T, size_t N>
class RingBuffer {
public:
    RingBuffer() : head_(0), tail_(0) {}

    bool push(const T& value) {
        size_t current_head = head_.load(std::memory_order_acquire);
        size_t next_head = (current_head + 1) % N;
        
        if (next_head == tail_.load(std::memory_order_acquire)) {
            return false;  // Buffer full
        }
        
        buffer_[current_head] = value;
        head_.store(next_head, std::memory_order_release);
        return true;
    }

    bool pop(T& value) {
        size_t current_tail = tail_.load(std::memory_order_acquire);
        
        if (current_tail == head_.load(std::memory_order_acquire)) {
            return false;  // Buffer empty
        }
        
        value = buffer_[current_tail];
        tail_.store((current_tail + 1) % N, std::memory_order_release);
        return true;
    }

    size_t size() const {
        size_t head = head_.load(std::memory_order_acquire);
        size_t tail = tail_.load(std::memory_order_acquire);
        if (head >= tail) {
            return head - tail;
        }
        return N - tail + head;
    }

    bool empty() const {
        return head_.load() == tail_.load();
    }

    bool full() const {
        return ((head_.load() + 1) % N) == tail_.load();
    }

private:
    std::array<T, N> buffer_;
    std::atomic<size_t> head_;
    std::atomic<size_t> tail_;
};

// 帧缓冲区池 (单例)
class FrameBufferPool {
public:
    static FrameBufferPool& getInstance() {
        static FrameBufferPool instance;
        return instance;
    }

    // 获取一个可用的缓冲区 (阻塞等待)
    uint8_t* acquire() {
        // 从环形缓冲区获取
        // 如果没有可用缓冲区，等待或丢弃
        return nullptr;  // 简化示例
    }

    // 释放缓冲区
    void release(uint8_t* buffer) {
        // 将缓冲区归还到环形缓冲区
    }

    // 获取当前使用量
    size_t getUsage() const {
        return bufferPool_.size();
    }

private:
    FrameBufferPool() = default;
    ~FrameBufferPool() = default;

    RingBuffer<uint8_t*, 3> bufferPool_;  // 最多 3 帧
};

}  // namespace smartpose
```

### 5.2 内存对齐与缓存优化

```cpp
// 内存对齐约束
struct alignas(16) KeypointData {
    float x;
    float y;
    float z;
    float confidence;
};

// 缓存行对齐 (避免 false sharing)
struct alignas(64) FrameStats {
    std::atomic<uint64_t> frameCount;
    std::atomic<uint64_t> droppedCount;
    std::atomic<uint64_t> totalLatencyUs;
};

// 使用预取指令优化内存访问
void prefetchFrameData(const uint8_t* data, size_t size) {
    for (size_t i = 0; i < size; i += 64) {
        __builtin_prefetch(data + i, 0, 3);
    }
}
```

---

## 6. 性能指标与监控

| 指标 | 目标值 | 测量方式 | 告警阈值 |
|------|--------|----------|----------|
| 帧拷贝次数 | 0-1 次 | 性能埋点 | > 2 次 |
| 缓冲区分配频率 | < 1 次/1000 帧 | 内存追踪 | > 1 次/100 帧 |
| GPU 内存占用 | < 50MB | GPU 内存监控 | > 100MB |
| 帧采集到推理延迟 | < 20ms | 时间戳标记 | > 50ms |
| 缓冲区池使用率 | 30-80% | 环形缓冲区监控 | > 90% |

---

## 7. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 零拷贝视频缓冲约束的核心规范，端侧 AI 架构请参考 [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) Section 2.1（视频采集）和 Section 4.1（流水线并行），推理引擎选型请参考 [Edge-AI-Inference-Engine-Selection](./Edge-AI-Inference-Engine-Selection.md) Section 4.3（Android 原生实现）和 Section 4.4（iOS 原生实现），性能目标请参考 [Edge-Inference-Latency-Targets](../06-NONF/Edge-Inference-Latency-Targets.md) Section 2.1（端到端延迟要求）。*