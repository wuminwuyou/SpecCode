# SmartPose - GWT规格：离线同步引擎

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [User-Story-Offline-PosePack](./User-Story-Offline-PosePack.md) — Section 3.1 (主流程：首次下载与离线使用), Section 4.2 (清单文件规范)
- [Offline-Sync-And-Conflict-Test](../05-QUAL/Offline-Sync-And-Conflict-Test.md) — Section 3.1 (离线包下载测试), Section 4.1 (训练记录同步测试), Section 4.2 (冲突解决测试)
- [Local-Storage-Cache-Architecture](../02-ARCH/Local-Storage-Cache-Architecture.md) — Section 3.1 (姿势包存储结构), Section 4.2 (缓存更新策略)
- [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) — Section 3.1 (下载超时配置), Section 4.2 (重试策略)
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 4.1 (姿势数据同步格式), Section 5.2 (训练记录上报格式)

---

## 1. GWT场景概述

| 属性 | 内容 |
|------|------|
| **GWT ID** | GWT-SYNC-001 |
| **场景名称** | 离线同步引擎 |
| **所属功能域** | 离线与同步体验 |
| **GWT类型** | 功能性规格 (Given-When-Then) |
| **优先级** | P0（Must Have） |
| **发布版本** | v1.0 MVP |
| **关联用户故事** | User-Story-Offline-PosePack (Section 3.1, 4.2) |

### 场景描述

用户在网络不稳定或无网络环境下进行训练时，系统需要将训练数据（匹配度、完成度、时长等）可靠地缓存在本地。当网络恢复后，同步引擎自动将离线训练记录上传到云端，处理可能的冲突，确保用户数据在不同设备间保持一致。

---

## 2. GWT规格 — 离线训练数据缓存

### 场景 2.1：离线模式下完成训练并缓存数据

**Given** 用户处于离线状态（无网络连接或网络不可用）
**And** 用户已下载至少一个姿势包到本地（离线包状态为"已下载"）
**And** 用户正在进行姿势训练

**When** 用户完成一个姿势训练（达标或完整完成训练时长）

**Then** 系统在 500ms 内将训练记录保存到本地缓存数据库
**And** 训练记录包含完整字段（见 Section 4.1 数据模型）
**And** 训练记录标记状态为"待同步"（sync_status = pending）
**And** 训练记录附带时间戳（设备本地时间）
**And** 系统显示"训练已完成，联网后将自动同步"的提示

**验证方式**：离线模式测试 + 数据库查询验证
**性能指标**：缓存写入延迟 < 500ms
**关联测试用例**：TC-SYNC-01 (Section 3.1)

---

### 场景 2.2：离线模式下多次训练记录的累积缓存

**Given** 用户处于离线状态
**And** 用户已完成第 1 次训练（已缓存 1 条记录）
**And** 用户继续训练

**When** 用户完成第 N 次训练（N ≤ 100，缓存容量上限）

**Then** 系统将第 N 条记录追加到本地缓存数据库
**And** 所有记录按时间戳顺序存储
**And** 缓存总记录数 ≤ 100 条（NFR-13, User-Story-Offline-PosePack Section 7.3）
**And** 当缓存达到 100 条时，系统提示"离线训练记录已达上限，请联网同步"
**And** 缓存记录不丢失（应用重启后仍可读取）

**验证方式**：缓存容量测试 + 持久化验证
**关联测试用例**：TC-SYNC-02 (Section 3.2)

---

### 场景 2.3：离线训练记录与姿势包的关联校验

**Given** 用户处于离线状态
**And** 用户已完成姿势包 P 的训练，训练记录 R 已缓存
**And** 姿势包 P 存储在本地

**When** 系统在同步前校验训练记录 R 的关联性

**Then** 系统验证训练记录 R 中引用的 pose_id 在本地姿势包索引中存在
**And** 验证姿势包版本与训练记录中记录的训练版本一致
**And** 如果姿势包已被删除或版本不匹配，训练记录标记为"孤立"（orphan）
**And** 孤立记录在同步时被过滤，不上传云端
**And** 系统在日志中记录孤立记录数量

**验证方式**：关联校验测试
**关联测试用例**：TC-SYNC-03 (Section 3.3)

---

## 3. GWT规格 — 网络恢复与自动同步

### 场景 3.1：网络恢复后自动触发同步

**Given** 用户处于离线状态
**And** 本地缓存中有 ≥ 1 条待同步训练记录（sync_status = pending）
**And** 本地缓存中有 ≥ 1 条待同步训练记录（sync_status = pending）

**When** 系统检测到网络恢复（Wi-Fi 或移动网络可用）

**Then** 系统在 10 秒内自动触发同步流程
**And** 同步引擎启动，状态显示为"正在同步训练记录..."
**And** 同步过程在后台执行，不阻塞用户继续训练
**And** 同步进度（已同步/总数）显示在设置页面或通知栏
**And** 同步完成后，更新本地记录状态为"已同步"（sync_status = synced）

**验证方式**：网络切换测试 + 同步日志验证
**性能指标**：同步触发延迟 < 10s
**关联测试用例**：TC-SYNC-04 (Section 3.4)

---

### 场景 3.2：同步过程中的断点续传与重试

**Given** 用户已触发同步流程，正在上传训练记录
**And** 当前同步进度为 30%（已上传 3 条/共 10 条）
**And** 网络在同步过程中发生中断

**When** 网络在 60 秒内恢复

**Then** 同步引擎从断点处继续上传（不重新上传已成功的记录）
**And** 已成功上传的记录状态更新为"已同步"
**And** 未上传的记录保持"待同步"状态
**And** 同步进度显示更新为从 30% 继续
**And** 如果网络在 60 秒内未恢复，同步任务标记为"暂停"，等待下次网络恢复

**验证方式**：网络中断恢复测试
**关联测试用例**：TC-SYNC-05 (Section 3.5)

---

### 场景 3.3：同步失败时的重试与降级策略

**Given** 系统已触发同步流程
**And** 云端 API 返回错误（500 服务器错误 / 401 认证失败 / 网络超时）

**When** 同步失败

**Then** 系统根据错误类型执行不同重试策略（Timeout-Retry-CircuitBreaker Section 4.2）：
  - 网络超时（timeout）：重试 3 次，间隔 2s, 5s, 10s（指数退避）
  - 服务器错误（5xx）：重试 3 次，间隔 10s, 30s, 60s
  - 认证失败（401）：触发重新登录流程，不自动重试
  - 其他错误：重试 3 次后标记为"同步失败"，提示用户手动重试
**And** 同步失败不影响本地缓存的训练记录（数据不丢失）
**And** 系统记录同步失败日志（含错误码、失败原因、时间）

**验证方式**：模拟各种错误响应
**关联测试用例**：TC-SYNC-06 (Section 3.6)

---

### 场景 3.4：手动触发同步

**Given** 用户处于联网状态
**And** 本地缓存中有待同步训练记录
**And** 自动同步未触发或用户希望立即同步

**When** 用户在设置页面点击"立即同步"按钮

**Then** 系统立即启动同步流程
**And** 同步过程显示实时进度
**And** 同步完成后显示"同步完成，已上传 X 条训练记录"提示
**And** 同步过程中用户可取消操作
**And** 手动同步与自动同步共享相同的重试和冲突处理机制

**验证方式**：手动同步功能测试
**关联测试用例**：TC-SYNC-07 (Section 3.7)

---

## 4. GWT规格 — 同步冲突处理

### 场景 4.1：训练记录时间戳冲突（同一训练记录在不同设备上生成）

**Given** 用户在设备 A 上离线完成训练，生成训练记录 R1（时间戳 T1）
**And** 用户在设备 B 上也离线完成了相同的训练，生成训练记录 R2（时间戳 T2）
**And** T2 > T1（设备 B 的记录较新）
**And** 两台设备均尝试同步到云端

**When** 云端检测到针对同一用户、同一姿势、同一天的重复训练记录

**Then** 系统应用"最新时间戳优先"策略（Last Write Wins）
**And** 保留时间戳较新的训练记录 R2
**And** 较旧的训练记录 R1 标记为"已合并"，但保留在历史记录中
**And** 系统在用户的时间线上显示两条记录，但仅将较新的用于统计数据
**And** 冲突解决日志记录在审计日志中

**验证方式**：多设备冲突测试
**关联测试用例**：TC-SYNC-08 (Section 4.1)

---

### 场景 4.2：训练记录数据字段冲突（同一记录在不同设备上有不同数据）

**Given** 用户在设备 A 上完成训练，记录匹配度分数为 82%
**And** 用户在设备 B 上同步了同一次训练（但数据不一致），记录匹配度分数为 78%
**And** 两条记录的 training_id 相同

**When** 云端检测到同 training_id 的记录冲突

**Then** 系统应用"完整数据优先"策略：
  - 比较两条记录的完整度（字段完整性）
  - 字段更完整的记录胜出
  - 如果完整度相同，采用时间戳较新的
**And** 被覆盖的记录数据合并到胜出记录的"历史版本"字段
**And** 系统通知用户存在数据冲突及解决方式

**验证方式**：数据冲突测试
**关联测试用例**：TC-SYNC-09 (Section 4.2)

---

### 场景 4.3：离线缓存数据与云端数据版本冲突（姿势包版本不一致）

**Given** 用户在离线状态下使用姿势包 v1.0 完成训练并缓存记录 R
**And** 用户在同步前，云端姿势包已更新到 v2.0
**And** v2.0 的关键点数据与 v1.0 不一致

**When** 系统尝试同步训练记录 R

**Then** 系统检测到姿势包版本不匹配（R.pose_version = v1.0, 云端最新 = v2.0）
**And** 训练记录 R 标记为"版本过时"，仍上传但附带版本标识
**And** 云端将 v1.0 记录归入"历史版本数据"，不参与最新统计
**And** 系统提示用户"检测到姿势包已更新，旧版本训练记录已归档"
**And** 用户可查看历史版本数据（在历史记录页面）

**验证方式**：版本冲突测试
**关联测试用例**：TC-SYNC-10 (Section 4.3)

---

### 场景 4.4：用户手动解决冲突

**Given** 系统检测到训练记录冲突，且自动策略无法解决
**And** 冲突类型为"数据差异过大"（匹配度分数差异 > 20%）

**When** 系统提示用户手动解决冲突

**Then** 系统在设置页面显示"待解决冲突"列表
**And** 冲突详情展示两条记录的数据对比（并排显示）
**And** 用户可选择保留记录 A、记录 B 或合并数据
**And** 用户选择后，系统应用用户选择并记录操作日志
**And** 如果用户未在 7 天内解决，系统自动应用"时间戳最新优先"策略

**验证方式**：手动解决冲突功能测试
**关联测试用例**：TC-SYNC-11 (Section 4.4)

---

## 5. GWT规格 — 同步引擎状态管理

### 场景 5.1：同步引擎启动与初始化

**Given** 用户首次启动应用
**And** 本地缓存数据库尚未初始化

**When** 系统初始化同步引擎

**Then** 系统在 1 秒内创建本地缓存数据库（SQLite / Realm）
**And** 创建训练记录表、同步日志表、冲突记录表
**And** 检查本地是否有待同步记录（首次为空）
**And** 同步引擎状态设置为"空闲"（idle）
**And** 初始化日志写入系统日志

**验证方式**：首次启动测试 + 数据库验证
**性能指标**：初始化延迟 < 1s
**关联测试用例**：TC-SYNC-12 (Section 5.1)

---

### 场景 5.2：同步引擎状态机转换

**Given** 同步引擎处于"空闲"状态

**When** 触发同步事件（自动或手动）

**Then** 引擎状态从"空闲" → "同步中"（syncing）
**And** 同步中的状态持续到同步完成或失败
**And** 同步完成后状态变为"空闲"
**And** 同步失败后状态变为"错误"（error），用户可重试
**And** 状态转换记录在同步日志中

**验证方式**：状态机测试
**关联测试用例**：TC-SYNC-13 (Section 5.2)

---

### 场景 5.3：同步引擎与云端通信协议适配

**Given** 同步引擎准备上传训练记录到云端
**And** 系统遵循 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 5.2

**When** 系统构造同步请求

**Then** 请求格式符合 Protocol Specs Section 5.2 要求：
  - Endpoint: POST /api/v1/training/sync
  - Headers: Authorization: Bearer {jwt_token}, Content-Type: application/json
  - Body: { user_id, device_id, records: [ {...训练记录...} ], sync_timestamp }
**And** 记录数组中的每条记录包含：pose_id, pose_version, match_score, duration_sec, completed_at, keypoint_data_snapshot
**And** 请求体大小 < 1MB（单次同步最多 100 条记录）
**And** 响应格式遵循 Protocol Specs Section 5.3

**验证方式**：API 契约测试
**关联测试用例**：TC-SYNC-14 (Section 5.3)

---

## 6. GWT规格 — 数据完整性保护

### 场景 6.1：缓存数据加密存储

**Given** 系统正在本地缓存训练记录
**And** 用户设备已开启数据加密

**When** 系统写入缓存数据

**Then** 训练记录在存储前使用 AES-256 加密
**And** 加密密钥由设备安全硬件（Keystore / Secure Enclave）保护
**And** 读取时自动解密
**And** 缓存数据在应用卸载时自动清除

**验证方式**：数据加密验证
**关联测试用例**：TC-SYNC-15 (Section 6.1)

---

### 场景 6.2：缓存数据完整性校验（防篡改）

**Given** 系统已缓存训练记录 R 到本地
**And** 系统在写入时计算了记录的校验和（checksum）

**When** 系统在读取记录时校验完整性

**Then** 系统重新计算记录的校验和
**And** 与存储的校验和比对
**And** 如果校验和不一致，记录标记为"损坏"（corrupted）
**And** 损坏记录不参与同步，系统提示用户"检测到数据损坏，请重新训练"
**And** 损坏记录保留在隔离区以供诊断

**验证方式**：数据完整性测试（模拟篡改）
**关联测试用例**：TC-SYNC-16 (Section 6.2)

---

### 场景 6.3：同步过程中的事务性保证

**Given** 系统正在同步 10 条训练记录
**And** 已成功上传 5 条，第 6 条上传失败

**When** 同步过程中发生部分失败

**Then** 已成功上传的 5 条记录状态更新为"已同步"
**And** 未上传的 5 条记录保持"待同步"状态
**And** 系统不执行回滚（已上传记录不回退）
**And** 失败记录在下次同步时重试
**And** 同步日志记录本次同步的详细结果

**验证方式**：部分失败测试
**关联测试用例**：TC-SYNC-17 (Section 6.3)

---

## 7. 数据模型

### 7.1 离线训练记录缓存模型

```json
{
  "record_id": "rec_20260821_001",
  "user_id": "user_001",
  "device_id": "device_abc123",
  "pose_id": "pose_001",
  "pose_name": "下犬式",
  "pose_version": "2.1.0",
  "match_score": 87,  // 0-100
  "match_history": [45, 62, 78, 85, 87, 90, 88, 87],
  "duration_seconds": 45,
  "started_at": "2026-08-21T10:00:00Z",
  "completed_at": "2026-08-21T10:00:45Z",
  "training_type": "single_pose",  // enum: single_pose, sequence
  "sequence_id": null,  // 如果是序列训练，记录序列ID
  "keypoint_snapshot": {
    // 完成时的关键点数据快照（压缩存储）
    "keypoints": [[0.50, 0.15, 0.00], [0.47, 0.13, 0.01], ...]
  },
  "deviation_analysis": {
    "max_deviation_keypoint": "left_elbow",
    "max_deviation_value": 0.12,
    "deviation_count": 3
  },
  "sync_status": "pending",  // enum: pending, syncing, synced, failed, orphan
  "sync_attempts": 0,
  "last_sync_attempt": null,
  "checksum": "sha256:a1b2c3d4...",
  "created_at": "2026-08-21T10:00:45Z",
  "updated_at": "2026-08-21T10:00:45Z"
}
```

### 7.2 同步冲突记录模型

```json
{
  "conflict_id": "conf_20260821_001",
  "user_id": "user_001",
  "record_id_a": "rec_20260821_001",
  "record_id_b": "rec_20260821_002",
  "device_id_a": "device_abc123",
  "device_id_b": "device_def456",
  "conflict_type": "timestamp_conflict",  // enum: timestamp, data_field, version, other
  "conflict_details": {
    "field_a": { "match_score": 87, "duration_sec": 45, "completed_at": "2026-08-21T10:00:45Z" },
    "field_b": { "match_score": 78, "duration_sec": 42, "completed_at": "2026-08-21T10:05:30Z" },
    "differing_fields": ["match_score", "duration_sec", "completed_at"]
  },
  "resolution_strategy": "pending",  // enum: pending, manual, auto_latest, auto_complete, auto_custom
  "resolved_at": null,
  "resolved_by": null,
  "resolved_value": null,
  "created_at": "2026-08-21T11:00:00Z"
}
```

### 7.3 同步日志模型

```json
{
  "log_id": "log_20260821_001",
  "sync_session_id": "session_20260821_001",
  "user_id": "user_001",
  "trigger_type": "auto_network",  // enum: auto_network, manual, auto_scheduled
  "records_attempted": 10,
  "records_succeeded": 8,
  "records_failed": 2,
  "records_conflicted": 0,
  "sync_started_at": "2026-08-21T10:30:00Z",
  "sync_completed_at": "2026-08-21T10:30:15Z",
  "sync_duration_ms": 15234,
  "error_details": [
    {
      "record_id": "rec_20260821_009",
      "error_code": "TIMEOUT",
      "error_message": "Request timeout after 30s",
      "retry_count": 3
    }
  ],
  "network_type": "wifi",
  "sync_status": "partial_success"  // enum: success, partial_success, failed
}
```

---

## 8. 性能验收汇总

| 性能指标 | 目标值 | GWT场景 | 测量方式 |
|----------|--------|---------|----------|
| 缓存写入延迟 | < 500ms | 场景 2.1 | 性能埋点 |
| 同步触发延迟（网络恢复后） | < 10s | 场景 3.1 | 性能埋点 |
| 单条记录同步延迟（4G） | < 2s | 场景 3.1 | 性能埋点 |
| 单条记录同步延迟（Wi-Fi） | < 500ms | 场景 3.1 | 性能埋点 |
| 缓存容量上限 | 100 条 | 场景 2.2 | 数据库容量测试 |
| 数据库初始化延迟 | < 1s | 场景 5.1 | 性能埋点 |
| 同步重试间隔（指数退避） | 2s, 5s, 10s | 场景 3.3 | 时序测试 |
| 冲突检测延迟（云端） | < 3s | 场景 4.1-4.3 | API响应时间 |

---

## 9. 数据埋点需求

| 事件名称 | 触发时机 | 关键参数 | 关联场景 |
|----------|----------|----------|----------|
| training_cache_write | 缓存训练记录 | {record_id, pose_id, match_score, duration_sec, is_offline} | 场景 2.1 |
| training_cache_queue_size | 缓存队列状态变化 | {queue_size, sync_status_counts: {pending, synced, failed}} | 场景 2.2 |
| sync_trigger | 同步触发 | {trigger_type, pending_count, network_type} | 场景 3.1 |
| sync_start | 同步开始 | {session_id, record_count, trigger_type} | 场景 3.1 |
| sync_progress | 同步进度更新 | {session_id, completed, total, progress_percent} | 场景 3.2 |
| sync_complete | 同步完成 | {session_id, success_count, fail_count, conflict_count, duration_ms} | 场景 3.1 |
| sync_fail | 同步失败 | {session_id, error_code, retry_count, records_failed} | 场景 3.3 |
| sync_conflict_detected | 冲突检测 | {conflict_id, conflict_type, records_involved} | 场景 4.1-4.3 |
| sync_conflict_resolved | 冲突解决 | {conflict_id, resolution_strategy, resolved_by: auto/manual} | 场景 4.4 |
| sync_manual_trigger | 手动触发同步 | {pending_count, network_type} | 场景 3.4 |
| sync_data_corruption | 数据损坏检测 | {record_id, checksum_mismatch} | 场景 6.2 |

---

## 10. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Product Team |

---

*本 GWT 规格是离线同步引擎的核心功能规范，详细测试用例请参考 [Offline-Sync-And-Conflict-Test](../05-QUAL/Offline-Sync-And-Conflict-Test.md) Section 3.1（离线包下载测试）、Section 4.1（训练记录同步测试）和 Section 4.2（冲突解决测试），技术实现请参考 [Local-Storage-Cache-Architecture](../02-ARCH/Local-Storage-Cache-Architecture.md) Section 3.1（姿势包存储结构）和 Section 4.2（缓存更新策略），异常处理策略请参考 [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) Section 3.1（下载超时配置）和 Section 4.2（重试策略），通信协议请参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 4.1（姿势数据同步格式）和 Section 5.2（训练记录上报格式）。*