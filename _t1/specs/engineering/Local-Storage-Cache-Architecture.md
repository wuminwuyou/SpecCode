# SmartPose - 架构设计：本地存储与缓存架构

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [User-Story-Offline-PosePack](./User-Story-Offline-PosePack.md) — Section 4.1 (离线姿势包文件结构), Section 4.2 (清单文件规范), Section 4.3 (本地存储管理)
- [Forbidden-Libraries-And-AntiPatterns](../03-ENGR/Forbidden-Libraries-And-AntiPatterns.md) — Section 3.1 (禁止的存储库), Section 4.2 (反模式: 滥用SharedPreferences)
- [Data-Flow-And-State-Topology](./Data-Flow-And-State-Topology.md) — Section 3.2 (本地数据持久化流), Section 4.3 (缓存失效策略)
- [GWT-Offline-Sync-Engine](./GWT-Offline-Sync-Engine.md) — Section 4.1 (训练记录缓存模型), Section 7.1 (离线训练记录缓存模型)
- [Cloud-Backend-Microservices](./Cloud-Backend-Microservices.md) — Section 5.2 (云端数据存储), Section 6.3 (数据一致性保证)

---

## 1. 架构概述

### 1.1 架构定位

本地存储与缓存层是 SmartPose 移动应用的"离线数据中枢"，负责：
- 姿势包文件的本地存储与管理
- 训练记录的高性能持久化
- 用户配置与画像的快速读写
- 应用状态与缓存数据的有效管理
- 离线优先策略的数据保障

### 1.2 架构原则

| 原则 | 说明 |
|------|------|
| **离线优先** | 所有核心数据在本地有完整副本，云端仅作为同步和备份目标 |
| **读写分离** | 高频读数据使用键值缓存，结构化数据使用关系型存储，大文件使用文件系统 |
| **容量可控** | 存储占用有明确上限，超限时有优雅的降级和清理策略 |
| **数据安全** | 敏感数据加密存储，密钥由设备安全硬件保护 |
| **性能透明** | 所有存储操作有明确的性能指标和可观测性 |

---

## 2. 存储分层架构

### 2.1 三层存储模型

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                            应用数据访问层                                   │
│  ┌─────────────────────────────────────────────────────────────────────┐   │
│  │  Repository Layer (领域层仓储)                                     │   │
│  │  IPoseRepository | ITrainingRecordRepository | IUserProfileRepository│   │
│  └─────────────────────────────────────────────────────────────────────┘   │
├─────────────────────────────────────────────────────────────────────────────┤
│                            存储抽象层                                       │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  │
│  │  键值存储     │  │  关系型存储   │  │  文件存储    │  │  缓存存储    │  │
│  │  (MMKV)      │  │  (SQLite)    │  │  (RNFS)     │  │  (LRU Cache) │  │
│  └──────────────┘  └──────────────┘  └──────────────┘  └──────────────┘  │
├─────────────────────────────────────────────────────────────────────────────┤
│                            数据分类与映射                                   │
│  ┌────────────────────────────────────────────────────────────────────┐   │
│  │  用户配置  │  训练记录  │  姿势包文件  │  模型文件  │  图片缓存   │   │
│  │  用户画像  │  同步队列  │  姿势索引   │  缓存模型  │  日志文件   │   │
│  └────────────────────────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────────────────────────┘
```

### 2.2 存储技术选型

| 存储类型 | 技术方案 | 适用场景 | 选型理由 |
|----------|----------|----------|----------|
| **键值存储** | MMKV (react-native-mmkv) | 用户配置、训练目标、偏好设置、同步状态 | 高性能、支持多进程、跨平台、小数据读写 < 1ms |
| **关系型存储** | SQLite (react-native-sqlite-storage) | 训练记录、姿势索引、订单记录、审计日志 | 结构化查询、事务支持、数据完整性保证 |
| **文件存储** | react-native-fs | 姿势包文件、模型文件、图片/音频资源 | 大文件支持、流式读写、目录管理 |
| **内存缓存** | LRU Cache (自实现) | 姿势元数据、最近训练记录、骨架关键点快照 | 高速访问、容量可控、自动淘汰 |

---

## 3. 存储模块详细设计

### 3.1 键值存储 (MMKV)

| 属性 | 设计决策 |
|------|----------|
| **初始化** | 应用启动时同步初始化，单例模式 |
| **加密** | AES-256 加密，密钥由设备 Keystore 保护 |
| **多实例** | 按业务模块隔离存储实例：`config`, `user`, `cache`, `sync` |
| **性能指标** | 单次读写 < 1ms，批量写入 < 10ms (100条) |

**存储实例划分**：

| 实例名称 | 存储数据 | 加密级别 | 读写频率 | 数据量估算 |
|----------|----------|----------|----------|-----------|
| `config` | 应用配置、特性开关、最后一次使用的姿势 | 标准 | 低 (启动时读取) | < 50KB |
| `user` | 用户画像、训练目标、偏好设置、JWT Token | 高 (AES-256) | 中 (每次会话更新) | < 100KB |
| `cache` | 训练记录缓存、推荐结果缓存、姿势列表缓存 | 标准 | 高 (频繁读写) | < 5MB |
| `sync` | 同步状态、待同步记录数、上次同步时间 | 标准 | 中 (同步时更新) | < 50KB |

**关键数据存储规范**：

```typescript
// 用户画像存储键值映射
const USER_KEYS = {
  PROFILE: 'user:profile',
  TRAINING_GOAL: 'user:training_goal',  // 'fat_loss' | 'muscle_gain' | 'flexibility' | 'rehabilitation'
  TRAINING_LEVEL: 'user:training_level',  // 'beginner' | 'intermediate' | 'advanced'
  PREFERENCES: 'user:preferences',  // 序列化JSON
  LAST_TRAINING_DATE: 'user:last_training_date',
  TOTAL_SESSIONS: 'user:total_sessions',
  JWT_TOKEN: 'user:jwt_token',  // 加密存储
  REFRESH_TOKEN: 'user:refresh_token',  // 加密存储
};

// 缓存键值映射
const CACHE_KEYS = {
  RECOMMEND_RESULT: 'cache:recommend:result',  // 24小时过期
  RECOMMEND_EXPIRY: 'cache:recommend:expiry',
  POSE_LIST_CACHE: 'cache:pose:list',  // 1小时过期
  TRAINING_RECENT: 'cache:training:recent',  // 最近5条
  SYNC_PENDING_COUNT: 'cache:sync:pending_count',
};
```

### 3.2 关系型存储 (SQLite)

| 属性 | 设计决策 |
|------|----------|
| **初始化** | 应用启动时异步初始化，创建所有表结构 |
| **并发** | 支持多线程读写 (WAL 模式) |
| **迁移** | 版本化管理，增量迁移脚本 |
| **性能指标** | 单条插入 < 10ms，批量插入 (100条) < 200ms，复杂查询 < 50ms |

**数据库Schema设计**：

```sql
-- ============================================================
-- 表1: training_records (训练记录表)
-- ============================================================
CREATE TABLE training_records (
  record_id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL,
  pose_id TEXT NOT NULL,
  pose_version TEXT NOT NULL,
  match_score INTEGER NOT NULL,           -- 0-100
  duration_seconds INTEGER NOT NULL,
  started_at INTEGER NOT NULL,            -- Unix timestamp (毫秒)
  completed_at INTEGER NOT NULL,
  training_type TEXT NOT NULL,            -- 'single_pose' | 'sequence'
  sequence_id TEXT,
  keypoint_snapshot TEXT,                 -- JSON, 压缩存储
  deviation_analysis TEXT,                -- JSON
  sync_status TEXT DEFAULT 'pending',     -- 'pending' | 'syncing' | 'synced' | 'failed'
  sync_attempts INTEGER DEFAULT 0,
  last_sync_attempt INTEGER,
  checksum TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE INDEX idx_records_user_id ON training_records(user_id);
CREATE INDEX idx_records_pose_id ON training_records(pose_id);
CREATE INDEX idx_records_sync_status ON training_records(sync_status);
CREATE INDEX idx_records_completed_at ON training_records(completed_at);

-- ============================================================
-- 表2: pose_index (姿势索引表)
-- ============================================================
CREATE TABLE pose_index (
  pose_id TEXT PRIMARY KEY,
  pose_name TEXT NOT NULL,
  pose_name_en TEXT NOT NULL,
  type TEXT NOT NULL,                     -- 'yoga' | 'fitness' | 'rehabilitation' | 'dance'
  difficulty INTEGER NOT NULL,            -- 1-5
  version TEXT NOT NULL,
  package_path TEXT NOT NULL,             -- 本地存储路径
  package_size INTEGER NOT NULL,
  is_offline INTEGER DEFAULT 0,           -- 0: 未下载, 1: 已下载
  is_marketplace INTEGER DEFAULT 0,
  creator_id TEXT,
  price REAL,
  downloaded_at INTEGER,
  last_used_at INTEGER,
  checksum TEXT,
  metadata TEXT                          -- JSON, 扩展元数据
);

CREATE INDEX idx_pose_type ON pose_index(type);
CREATE INDEX idx_pose_offline ON pose_index(is_offline);
CREATE INDEX idx_pose_difficulty ON pose_index(difficulty);

-- ============================================================
-- 表3: sync_queue (同步队列表)
-- ============================================================
CREATE TABLE sync_queue (
  queue_id TEXT PRIMARY KEY,
  record_id TEXT NOT NULL,
  user_id TEXT NOT NULL,
  action TEXT NOT NULL,                   -- 'create' | 'update' | 'delete'
  payload TEXT NOT NULL,                  -- JSON
  priority INTEGER DEFAULT 0,             -- 0: 低, 1: 中, 2: 高
  status TEXT DEFAULT 'pending',          -- 'pending' | 'processing' | 'completed' | 'failed'
  retry_count INTEGER DEFAULT 0,
  max_retries INTEGER DEFAULT 3,
  last_attempt_at INTEGER,
  error_message TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE INDEX idx_sync_queue_status ON sync_queue(status);
CREATE INDEX idx_sync_queue_priority ON sync_queue(priority DESC);

-- ============================================================
-- 表4: conflict_records (冲突记录表)
-- ============================================================
CREATE TABLE conflict_records (
  conflict_id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL,
  record_id_a TEXT NOT NULL,
  record_id_b TEXT NOT NULL,
  device_id_a TEXT NOT NULL,
  device_id_b TEXT NOT NULL,
  conflict_type TEXT NOT NULL,            -- 'timestamp' | 'data_field' | 'version'
  conflict_details TEXT NOT NULL,         -- JSON
  resolution_strategy TEXT DEFAULT 'pending',  -- 'pending' | 'manual' | 'auto_latest'
  resolved_at INTEGER,
  resolved_by TEXT,
  resolved_value TEXT,
  created_at INTEGER NOT NULL
);

CREATE INDEX idx_conflict_user_id ON conflict_records(user_id);
CREATE INDEX idx_conflict_strategy ON conflict_records(resolution_strategy);

-- ============================================================
-- 表5: audit_logs (审计日志表)
-- ============================================================
CREATE TABLE audit_logs (
  log_id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL,
  action_type TEXT NOT NULL,              -- 'training_complete' | 'pose_download' | 'sync_trigger' | 'conflict_resolved'
  entity_type TEXT NOT NULL,              -- 'training_record' | 'pose_package' | 'sync' 
  entity_id TEXT NOT NULL,
  details TEXT,                           -- JSON
  device_id TEXT,
  ip_address TEXT,
  created_at INTEGER NOT NULL
);

CREATE INDEX idx_audit_user_id ON audit_logs(user_id);
CREATE INDEX idx_audit_action_type ON audit_logs(action_type);
CREATE INDEX idx_audit_created_at ON audit_logs(created_at);
```

**数据库版本迁移策略**：

| 版本 | 变更内容 | 迁移脚本 |
|------|----------|----------|
| v1.0.0 | 初始表结构 (5张表) | — |
| v1.1.0 | 添加 `marketplace` 相关字段到 `pose_index` | ALTER TABLE ADD COLUMN |
| v1.2.0 | 添加 `refund_status` 到订单相关表 | 新建表 + 数据迁移 |
| v1.3.0 | 添加索引优化查询性能 | CREATE INDEX IF NOT EXISTS |

### 3.3 文件存储 (RNFS)

| 属性 | 设计决策 |
|------|----------|
| **根目录** | `{AppDataDir}/smartpose/` |
| **子目录** | 按业务模块划分，详见目录结构 |
| **文件命名** | `{pose_id}_{version}.{ext}` 或 `{type}_{id}_{timestamp}.{ext}` |
| **清理策略** | 按存储配额自动清理最旧或最久未使用文件 |

**文件目录结构**：

```
{AppDataDir}/smartpose/
├── packages/                           # 姿势包存储
│   ├── pose_001_downward_dog/
│   │   ├── manifest.json
│   │   ├── pose_model.tflite
│   │   ├── pose_data.json
│   │   └── assets/
│   │       ├── preview_thumbnail.jpg
│   │       ├── guide_video.mp4
│   │       └── audio_guide_zh.mp3
│   ├── pose_002_plank/
│   └── ...
├── models/                             # 通用模型缓存
│   ├── base_detector_v3.2.1.tflite
│   └── base_detector_v3.3.0.tflite
├── cache/                              # 临时缓存文件
│   ├── thumbnails/                    # 缩略图缓存 (LRU)
│   │   ├── pose_001_thumb.jpg
│   │   └── pose_002_thumb.jpg
│   ├── frame_buffer/                  # 视频帧临时缓存 (环形缓冲区)
│   │   ├── frame_0001.nv12
│   │   └── frame_0002.nv12
│   └── temp_downloads/                # 临时下载目录 (断点续传)
│       ├── pose_003.partial
│       └── pose_004.partial
├── logs/                               # 应用日志
│   ├── app_2026-08-21.log
│   └── crash_2026-08-21.log
└── exports/                            # 导出/分享数据
    └── training_report_2026-08-21.json
```

**文件存储配额管理**：

| 存储区域 | 配额上限 | 清理策略 | 触发时机 |
|----------|----------|----------|----------|
| 姿势包 (`packages/`) | 无上限 (用户管理) | 用户手动删除 | 用户操作 |
| 模型缓存 (`models/`) | 30MB | LRU (保留最新2个版本) | 新模型下载时 |
| 缩略图缓存 (`cache/thumbnails/`) | 50MB | LRU (删除最旧20%) | 超过配额时 |
| 帧缓冲区 (`cache/frame_buffer/`) | 15MB | 循环覆盖 (保留3帧) | 每帧写入后 |
| 临时下载 (`cache/temp_downloads/`) | 100MB | 自动清理 (24小时未完成) | 定时任务 |
| 日志文件 (`logs/`) | 20MB | 按日期轮转 (保留7天) | 每天凌晨 |
| 导出文件 (`exports/`) | 20MB | 用户手动清理 | 用户操作 |

### 3.4 内存缓存 (LRU Cache)

| 属性 | 设计决策 |
|------|----------|
| **实现方式** | 自定义 LRU Cache (LinkedHashMap 风格) |
| **容量上限** | 100 个条目 或 20MB (取先达到者) |
| **淘汰策略** | LRU (Least Recently Used) |
| **线程安全** | 使用互斥锁保证读写安全 |

**缓存数据分类**：

| 缓存项 | 内容 | 容量 | 过期时间 |
|--------|------|------|----------|
| 姿势元数据 | 姿势基础信息、难度、标签 | 50条 | 1小时 (可刷新) |
| 训练记录最近 | 最近 5 条训练记录 | 5条 | 无 (内存常驻) |
| 骨架关键点快照 | 最近 3 帧的骨架数据 | 3帧 | 100ms |
| 推荐结果 | 推荐姿势列表 | 20条 | 12小时 |
| 姿势库索引 | 所有姿势的轻量索引 | 全部 | 启动时重建 |

**LRU Cache 接口**：

```typescript
interface ICacheEntry<T> {
  key: string;
  value: T;
  size: number;  // 字节数
  timestamp: number;
  ttl?: number;  // 毫秒
}

interface ILRUCache<K, V> {
  get(key: K): V | null;
  put(key: K, value: V, ttl?: number): void;
  remove(key: K): void;
  clear(): void;
  size(): number;
  keys(): K[];
  hitRate(): number;  // 缓存命中率
  evictionCount(): number;  // 淘汰次数
}
```

---

## 4. 数据一致性保证

### 4.1 事务管理

| 操作场景 | 事务边界 | 回滚策略 |
|----------|----------|----------|
| 训练记录保存 | 单条记录插入 | 插入失败 → 不更新内存缓存 |
| 姿势包下载完成 | 写入姿势索引 + 更新离线状态 | 任一失败 → 回滚所有变更 |
| 同步完成 | 更新训练记录状态 + 删除同步队列项 | 状态更新失败 → 队列项不删除 |
| 用户画像更新 | 键值存储更新 + 数据库索引更新 | 任一失败 → 所有变更回滚 |

### 4.2 缓存与持久化一致性

**读写策略** (Cache-Aside Pattern)：

```
[读操作]
1. 查询内存缓存
2. 命中 → 返回
3. 未命中 → 查询持久化存储 (SQLite / MMKV)
4. 将结果写入缓存
5. 返回结果

[写操作]
1. 更新持久化存储 (优先)
2. 持久化成功后 → 更新/失效内存缓存
3. 持久化失败 → 不更新缓存
```

### 4.3 离线数据完整性校验

| 校验类型 | 触发时机 | 校验方法 |
|----------|----------|----------|
| 姿势包完整性 | 下载完成后、应用启动时 | SHA-256 校验和比对 |
| 训练记录完整性 | 读取时、同步前 | 记录级 Checksum 验证 |
| 数据库完整性 | 应用启动时 | PRAGMA integrity_check |
| 配置文件完整性 | 读取时 | JSON 格式验证 + 必需字段检查 |

---

## 5. 存储性能优化策略

### 5.1 读写优化

| 优化策略 | 实施方式 | 预期效果 |
|----------|----------|----------|
| **批量写入** | SQLite 事务批量提交 (每100条) | 写入速度提升 10x |
| **异步写入** | 非关键数据异步写入 (不阻塞主线程) | UI 响应不延迟 |
| **索引优化** | 高查询频次字段建立索引 | 查询速度提升 5x |
| **定期压缩** | 每周执行 VACUUM 和 REINDEX | 数据库大小减少 30% |
| **读写分离** | 使用 WAL 模式 | 读写并发性能提升 |

### 5.2 存储空间管理

```
┌─────────────────────────────────────────────────────────────────┐
│                    存储空间管理任务                              │
├─────────────────────────────────────────────────────────────────┤
│                                                                 │
│  [应用启动时]                                                    │
│    ├─ 检查总存储空间                                             │
│    ├─ 如果 < 200MB → 触发快速清理:                              │
│    │   ├─ 清除帧缓冲区 (释放 ~15MB)                            │
│    │   ├─ 清除缩略图缓存 (释放 ~50MB)                          │
│    │   └─ 清理过期临时下载文件 (释放 ~20MB)                    │
│    └─ 如果 < 100MB → 警告用户 + 引导手动清理                    │
│                                                                 │
│  [每天凌晨 2:00]                                                │
│    ├─ 清理 7 天前的日志文件                                     │
│    ├─ 清理 24 小时未完成的临时下载                              │
│    └─ 执行数据库 VACUUM (如需)                                 │
│                                                                 │
│  [新姿势包下载前]                                               │
│    ├─ 检查可用空间是否 ≥ 包大小 × 1.5                          │
│    ├─ 不足 → 触发 LRU 清理 (删除最旧未用姿势包)               │
│    └─ 仍不足 → 拒绝下载 + 引导用户清理                         │
│                                                                 │
└─────────────────────────────────────────────────────────────────┘
```

---

## 6. 安全与加密

### 6.1 数据加密分级

| 安全级别 | 数据类型 | 加密方式 | 密钥存储 |
|----------|----------|----------|----------|
| **Level 1 (最高)** | JWT Token, 支付信息, 用户真实姓名 | AES-256-GCM | Android Keystore / iOS Keychain |
| **Level 2 (高)** | 用户画像, 训练偏好, 设备ID | AES-256-CBC | 派生密钥 (基于设备ID) |
| **Level 3 (标准)** | 训练记录, 姿势包元数据 | 无加密 (仅应用沙箱保护) | — |
| **Level 4 (无)** | 姿势包文件, 模型文件, 图片/视频 | 无加密 | — |

### 6.2 密钥管理

```
┌─────────────────────────────────────────────────────────────────┐
│                       密钥层级架构                               │
├─────────────────────────────────────────────────────────────────┤
│                                                                 │
│  [主密钥] Master Key                                           │
│    ├─ 存储在 Android Keystore / iOS Keychain                   │
│    ├─ 设备绑定，不可导出                                        │
│    └─ 用于加密次级密钥                                          │
│                                                                 │
│  [次级密钥] Derived Keys                                       │
│    ├─ 从主密钥 + 应用盐值派生 (PBKDF2)                         │
│    ├─ 用于加密用户数据 (JWT, 支付信息)                         │
│    └─ 应用卸载时清除                                            │
│                                                                 │
│  [会话密钥] Session Keys                                       │
│    ├─ 内存中生成，应用退出即销毁                               │
│    ├─ 用于临时加密帧缓冲数据                                   │
│    └─ 不与持久化存储交互                                        │
│                                                                 │
└─────────────────────────────────────────────────────────────────┘
```

---

## 7. 存储接口与依赖注入

### 7.1 仓储接口定义

```typescript
// 姿势库仓储实现 (Infrastructure层)
class PoseRepositoryImpl implements IPoseRepository {
  constructor(
    private sqlite: SQLiteDatabase,
    private fileSystem: IFileSystem,
    private cache: ILRUCache<string, Pose>
  ) {}
  
  async getPoseById(id: string): Promise<Pose | null> {
    // 1. 检查内存缓存
    const cached = this.cache.get(id);
    if (cached) return cached;
    
    // 2. 查询 SQLite
    const result = await this.sqlite.query(
      'SELECT * FROM pose_index WHERE pose_id = ?', [id]
    );
    if (!result) return null;
    
    // 3. 构造 Pose 对象
    const pose = this.mapToPose(result);
    
    // 4. 写入缓存
    this.cache.put(id, pose);
    
    return pose;
  }
  
  async getOfflinePoses(): Promise<Pose[]> {
    const results = await this.sqlite.query(
      'SELECT * FROM pose_index WHERE is_offline = 1'
    );
    return results.map(this.mapToPose);
  }
  
  async savePose(pose: Pose): Promise<void> {
    // 1. 写入 SQLite
    await this.sqlite.execute(
      'INSERT OR REPLACE INTO pose_index (...) VALUES (...)',
      this.mapToRow(pose)
    );
    
    // 2. 更新缓存
    this.cache.put(pose.id, pose);
    
    // 3. 如果姿势包文件存在，写入文件系统
    if (pose.packagePath) {
      // 文件已在下载时写入
    }
  }
  
  // ... 其他方法
}

// 训练记录仓储实现
class TrainingRecordRepositoryImpl implements ITrainingRecordRepository {
  constructor(
    private sqlite: SQLiteDatabase,
    private cache: ILRUCache<string, TrainingRecord>,
    private mmkv: MMKVInstance
  ) {}
  
  async saveRecord(record: TrainingRecord): Promise<void> {
    // 1. 写入 SQLite
    await this.sqlite.execute(
      'INSERT INTO training_records (...) VALUES (...)',
      this.mapToRow(record)
    );
    
    // 2. 更新缓存 (最近记录)
    this.cache.put(record.recordId, record);
    
    // 3. 如果记录待同步，更新 MMKV 缓存计数
    if (record.syncStatus === 'pending') {
      const count = this.mmkv.getInt(CACHE_KEYS.SYNC_PENDING_COUNT) || 0;
      this.mmkv.setInt(CACHE_KEYS.SYNC_PENDING_COUNT, count + 1);
    }
  }
  
  async getPendingRecords(): Promise<TrainingRecord[]> {
    const results = await this.sqlite.query(
      'SELECT * FROM training_records WHERE sync_status = "pending" OR sync_status = "failed" ' +
      'ORDER BY created_at ASC LIMIT 100'
    );
    return results.map(this.mapToRecord);
  }
  
  async markAsSynced(recordIds: string[]): Promise<void> {
    if (recordIds.length === 0) return;
    
    const placeholders = recordIds.map(() => '?').join(',');
    await this.sqlite.execute(
      `UPDATE training_records SET sync_status = "synced", updated_at = ? WHERE record_id IN (${placeholders})`,
      [Date.now(), ...recordIds]
    );
    
    // 更新 MMKV 计数
    const current = this.mmkv.getInt(CACHE_KEYS.SYNC_PENDING_COUNT) || 0;
    this.mmkv.setInt(CACHE_KEYS.SYNC_PENDING_COUNT, Math.max(0, current - recordIds.length));
  }
}
```

### 7.2 依赖注入配置

```typescript
// 存储模块依赖注入配置
class StorageModule {
  static configure(container: Container): void {
    // 单例：SQLite 数据库
    container.registerSingleton<SQLiteDatabase>(
      'SQLiteDatabase',
      () => new SQLiteDatabase('smartpose.db', { 
        enableWAL: true,
        encryptionKey: KeyManager.getDatabaseKey()
      })
    );
    
    // 单例：MMKV 实例
    container.registerSingleton<MMKVInstance>(
      'MMKVInstance',
      () => new MMKVInstance({ id: 'smartpose', encryptionKey: KeyManager.getMMKVKey() })
    );
    
    // 单例：文件系统
    container.registerSingleton<IFileSystem>(
      'IFileSystem',
      () => new RNFSFileSystem({ baseDir: RNFS.DocumentDirectoryPath })
    );
    
    // 单例：LRU 缓存
    container.registerSingleton<ILRUCache<string, Pose>>(
      'PoseCache',
      () => new LRUCache({ maxSize: 50, maxBytes: 5 * 1024 * 1024 })
    );
    
    // 仓储注册
    container.registerSingleton<IPoseRepository>(
      'IPoseRepository',
      (c) => new PoseRepositoryImpl(
        c.resolve('SQLiteDatabase'),
        c.resolve('IFileSystem'),
        c.resolve('PoseCache')
      )
    );
    
    container.registerSingleton<ITrainingRecordRepository>(
      'ITrainingRecordRepository',
      (c) => new TrainingRecordRepositoryImpl(
        c.resolve('SQLiteDatabase'),
        c.resolve('TrainingRecordCache'),
        c.resolve('MMKVInstance')
      )
    );
  }
}
```

---

## 8. 性能指标与监控

| 指标名称 | 目标值 | 测量方式 | 告警阈值 |
|----------|--------|----------|----------|
| MMKV 读写延迟 (P95) | < 1ms | 性能埋点 | > 5ms |
| SQLite 查询延迟 (P95) | < 50ms | 性能埋点 | > 200ms |
| SQLite 批量插入 (100条) | < 200ms | 性能埋点 | > 500ms |
| 文件读取延迟 (1MB) | < 100ms | 性能埋点 | > 500ms |
| 内存缓存命中率 | > 80% | 统计计算 | < 60% |
| 数据库大小增长率 | < 10%/月 | 定期检查 | > 30%/月 |
| 存储空间使用率 | < 80% (配额) | 定期检查 | > 90% |

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 本地存储与缓存架构的核心设计文档，实现时请参考 [Forbidden-Libraries-And-AntiPatterns](../03-ENGR/Forbidden-Libraries-And-AntiPatterns.md) Section 3.1（禁止的存储库）和 Section 4.2（反模式：滥用 SharedPreferences），数据流设计请参考 [Data-Flow-And-State-Topology](./Data-Flow-And-State-Topology.md) Section 3.2（本地数据持久化流），离线同步机制请参考 [GWT-Offline-Sync-Engine](./GWT-Offline-Sync-Engine.md) Section 4.1（训练记录缓存模型），云端数据一致性请参考 [Cloud-Backend-Microservices](./Cloud-Backend-Microservices.md) Section 6.3（数据一致性保证）。*