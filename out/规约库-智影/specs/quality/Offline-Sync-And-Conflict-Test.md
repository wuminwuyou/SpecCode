# SmartPose - 质量与安全：离线同步与冲突测试

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [GWT-Offline-Sync-Engine](../01-PROD/GWT-Offline-Sync-Engine.md) — Section 2 (离线训练数据缓存), Section 3 (网络恢复与自动同步), Section 4 (同步冲突处理)
- [User-Story-Offline-PosePack](../01-PROD/User-Story-Offline-PosePack.md) — Section 2.1 (功能验收标准 AC-01~AC-10), Section 3.2 (异常场景), Section 7.3 (离线能力保证)
- [Local-Storage-Cache-Architecture](../02-ARCH/Local-Storage-Cache-Architecture.md) — Section 3.2 (SQLite 关系型存储 Schema), Section 4.3 (离线数据完整性校验)
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 4.3 (同步 API), Section 5.1 (离线包下载), Section 6 (WebSocket 心跳), Section 7.2 (增量同步节省 80-90%)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2.5 (数据同步服务 sync_records / sync_conflicts 表), Section 3.2 (异步事件)
- [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) — Section 3.1 (下载超时配置), Section 4.1~4.4 (重试策略/幂等/重试风暴防护), Section 7 (端侧策略)
- [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) — Section 3.1 (同步 API P99 < 500ms)
- [Privacy-OnDevice-Camera-Policy](./Privacy-OnDevice-Camera-Policy.md) — Section 4.2 (数据不上传保证)
- [OAuth2-JWT-Authentication-RBAC](./OAuth2-JWT-Authentication-RBAC.md) — Section 4.1 (JWT认证流程)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose **离线同步与冲突处理** 的完整测试方案，覆盖以下四大测试目标：

| 测试目标 | 验证内容 | 关联规格 |
|----------|----------|----------|
| **离线功能可用性** | 无网络环境下启动、姿势包使用、训练记录本地保存 | GWT-Offline-Sync-Engine Section 2、User-Story-Offline-PosePack AC-07 |
| **同步正确性** | 联网后批量上传、增量下载、实时同步、断点续传、幂等、分页 | Edge-Cloud-Protocol-Specs Section 4.3、6、7.2 |
| **冲突解决准确性** | timestamp/data_field/version 三类冲突的自动与手动解决 | Cloud-Backend-Microservices Section 2.5 |
| **数据一致性** | 端云记录核对、状态一致、删除同步（tombstone） | Local-Storage-Cache-Architecture Section 4 |

### 1.2 测试范围与引用基线

| 基线项 | 数值 | 来源 |
|--------|------|------|
| 离线包大小 | 约 14.8MB（14800000 字节） | Edge-Cloud-Protocol-Specs Section 5.1 |
| 下载 URL 有效期 | 3600s（不足 60s 需重新申请） | Edge-Cloud-Protocol-Specs Section 5.1、Timeout-Retry-CircuitBreaker Section 3.1 |
| 断点续传 | 分片 2MiB，HTTP Range，续传不整包重下 | Timeout-Retry-CircuitBreaker Section 3.2 |
| 增量同步 | 按时间戳/版本号，节省带宽 80-90% | Edge-Cloud-Protocol-Specs Section 7.2 |
| 冲突类型 | timestamp / data_field / version | Cloud-Backend-Microservices Section 2.5 |
| 冲突解决 | 自动（Last Write Wins / 完整数据优先）+ 手动 | Cloud-Backend-Microservices Section 2.5 |
| WebSocket 心跳 | 每 30s，客户端连续 2 次未收到 ack 判定失效 | Edge-Cloud-Protocol-Specs Section 6.4 |
| 同步 P99 | < 500ms | Cloud-API-P99-Latency-SLA Section 3.1 |
| 端侧重试 | 指数退避 + 全抖动，离线队列最大 5 次 | Timeout-Retry-CircuitBreaker Section 4.1~4.2 |

### 1.3 用例编号约定

本文档所有测试用例统一采用 **OS-xx** 编号，并在"映射"列标注对应的 GWT 场景（TC-SYNC-xx）与用户故事验收标准，保证可追溯。

---

## 2. 测试环境与网络模拟

### 2.1 网络模拟工具

| 工具 | 用途 | 适用平台 |
|------|------|----------|
| **Charles / Fiddler** | 断网、弱网限速、延迟注入、HTTP 重放 | iOS / Android |
| **Android Emulator Network 面板** | 网络类型切换（4G/5G/Wi-Fi/无网络） | Android |
| **iOS Network Link Conditioner** | 弱网（3G/Edge/高丢包）模拟 | iOS |
| **后端 Mock Server** | 模拟 5xx/4xx/超时/慢响应、注入冲突响应 | 全平台 |
| **Stubby / WireMock** | 同步 API 契约桩、幂等键校验 | 全平台 |

### 2.2 网络场景矩阵

| 场景 ID | 网络类型 | 描述 | 关键参数 |
|---------|----------|------|----------|
| NET-01 | Wi-Fi | 稳定高速（正常基线） | 带宽 ≥ 50Mbps，丢包 0% |
| NET-02 | 4G | 正常移动网络 | 带宽 20-40Mbps，丢包 < 1% |
| NET-03 | 5G | 高速移动网络 | 带宽 ≥ 100Mbps，延迟 < 20ms |
| NET-04 | 弱网 | 低带宽高延迟 | 带宽 200-500Kbps，延迟 300-800ms，丢包 3-5% |
| NET-05 | 断网 | 完全无网络 | 飞行模式 / 数据+Wi-Fi 全关 |
| NET-06 | 切换网络 | 过程中断切换 | Wi-Fi→4G、4G→Wi-Fi、4G→5G |
| NET-07 | 间歇性抖动 | 网络时断时续 | 每 30s 断 10s |

```
┌────────────────────────────────────────────────────────────────────────────┐
│                      网络模拟拓扑（离线同步测试环境）                          │
│                                                                            │
│   [测试设备 A]──┐                                                          │
│   (iOS 16)      ├──┬──[网络模拟器]──┬──[API Gateway (Mock)]──[Sync Service] │
│   [测试设备 B]──┘  │ (弱网/断网/切网) │        │              │            │
│   (Android 13)    └──[Charles/NDL]──┘        ▼              ▼            │
│                                             [CDN Mock]     [DB Mock]      │
│                                             (离线包下载)    (sync_records/  │
│                                                            sync_conflicts) │
└────────────────────────────────────────────────────────────────────────────┘
```

### 2.3 测试设备矩阵

| 设备 | 平台 | OS 版本 | 存储空间 | 用途 |
|------|------|---------|----------|------|
| 真机 A | iOS | 16.x | 128GB | 主测试机，断网/切网 |
| 真机 B | Android | 13.x | 64GB | 双设备冲突场景 |
| 模拟器 | Android | 14 | 可配置 | 存储空间满场景 |

---

## 3. 离线功能测试用例

### 3.1 用例列表

| 用例 ID | 前置条件 | 测试步骤 | 预期结果 | 优先级 | 映射 |
|---------|----------|----------|----------|--------|------|
| OS-01 | 已安装 App，断网（NET-05），已下载 ≥ 1 个姿势包 | 1. 开启飞行模式后冷启动 App；2. 观察首页加载；3. 进入"我的离线包" | 1. App 正常启动，不白屏不闪退；2. 首页使用本地缓存加载；3. 离线包列表完整展示（含大小/版本），状态为"可用" | P0 | GWT 5.1；US-OFF AC-07 |
| OS-02 | 断网（NET-05），下犬式姿势包已下载（v2.1.0） | 1. 打开下犬式离线包；2. 开启摄像头引导训练；3. 完成一次完整训练 | 1. 离线姿势加载启动 < 1s；2. 完整训练功能可用（摄像头+骨架识别+匹配度计算）；3. 生成训练记录 | P0 | GWT 2.1；US-OFF AC-07/TC-OFF-04 |
| OS-03 | 断网（NET-05），市场购买姿势包"肩颈舒缓"已支付且此前联网收到解锁推送 | 1. 进入离线包列表；2. 打开已购买姿势包训练 | 1. 已解锁姿势包离线可用（购买权益本地持久化）；2. 无需联网验证购买状态 | P0 | User-Story-Marketplace 购买解锁；Edge-Cloud-Protocol-Specs Section 6.3 |
| OS-04 | 断网（NET-05），已完成下犬式训练 | 1. 训练完成后返回首页；2. 杀进程重启；3. 查询本地缓存数据库 | 1. 500ms 内训练记录写入本地 SQLite；2. 记录完整字段 + 时间戳，sync_status = pending；3. 重启后记录仍在，不丢失 | P0 | GWT 2.1（TC-SYNC-01） |
| OS-05 | 断网（NET-05），已缓存 99 条待同步记录 | 1. 继续完成第 100、101 次训练 | 1. 第 100 条正常追加，按时间戳排序；2. 达 100 条上限时提示"离线训练记录已达上限，请联网同步"；3. 新训练记录不丢失但提示预警 | P1 | GWT 2.2（TC-SYNC-02）；US-OFF NFR-13 |
| OS-06 | 断网（NET-05），本地离线包文件被篡改/损坏 | 1. 启动 App；2. 打开损坏的姿势包 | 1. 启动时完整性校验失败（SHA-256 比对不一致）；2. 记录标记"损坏"（corrupted）；3. 提示"检测到数据损坏，请重新下载"，不崩溃 | P1 | GWT 6.2（TC-SYNC-16）；US-OFF 3.2 |
| OS-07 | 断网（NET-05），本地离线包 v1.0，云端已更新 v2.0（联网检查后缓存了更新标识） | 1. 离线使用 v1.0 包训练；2. 训练完成后查看记录 | 1. 训练记录附带 pose_version = v1.0；2. 离线包卡片显示"需更新"标识；3. 记录标记为"版本过时"，不影响离线训练 | P1 | GWT 4.3（TC-SYNC-10）；US-OFF AC-08 |

### 3.2 离线训练数据缓存流程（ASCII）

```
[训练完成]
    │
    ▼
[构造训练记录 (含 match_score / duration / completed_at)]
    │
    ▼
[本地 SQLite 写入 (事务)  < 500ms] ──失败──▶ [不更新内存缓存，提示重试]
    │
    ▼
[sync_status = pending, 更新 MMKV 待同步计数]
    │
    ▼
[检查缓存队列容量] ──= 100──▶ [提示"已达上限，请联网同步"]
    │
    ▼
[完成，UI 提示"训练已完成，联网后将自动同步"]
```

---

## 4. 同步测试用例

### 4.1 同步时序（联网后自动同步）

```
[网络恢复 (NET-01/02/03)]
    │
    ▼
[检测网络事件] ──────────────▶ [10s 内触发同步]
    │
    ▼
[POST /api/v1/sync/upload (每批 ≤ 100 条, < 1MB)]
    │                                   │
    ▼                                   ▼
[增量下载 GET /sync/download         [WebSocket 实时通道
  ?since_timestamp=上次同步时间]         (wss://.../ws/sync)]
    │                                   │
    ▼                                   ▼
[更新 sync_status = synced]      [推送 sync.record.created/
    │                              sync.record.conflict]
    ▼
[同步日志写入 (session_id / 成功/失败/冲突计数)]
```

### 4.2 用例列表

| 用例 ID | 前置条件 | 测试步骤 | 预期结果 | 优先级 | 映射 |
|---------|----------|----------|----------|--------|------|
| OS-08 | 断网累计 20 条待同步记录，恢复 Wi-Fi（NET-01） | 1. 观察自动同步触发；2. 查看同步进度与完成结果 | 1. 10s 内自动触发同步，后台执行不阻塞训练；2. 20 条全部上传，状态变 synced；3. 进度（已同步/总数）正确显示；4. 单条同步延迟（Wi-Fi）< 500ms | P0 | GWT 3.1（TC-SYNC-04） |
| OS-09 | 设备上次同步时间 2 天前，云端有 150 条新记录（含 10 条删除） | 1. 触发同步；2. 验证增量下载 | 1. 仅传输变更数据（增量，节省 80-90% 带宽）；2. 按 has_more 分页拉取（每页 ≤ 100）；3. deleted_ids 中的记录本地标记删除；4. new_timestamp 更新为下次增量起点 | P0 | Edge-Cloud-Protocol-Specs Section 4.3/7.2 |
| OS-10 | Wi-Fi（NET-01），WebSocket 已连接 | 1. 抓包观察心跳；2. 在设备 B 完成一条训练；3. 观察设备 A | 1. 客户端每 30s 发送 heartbeat，收到 heartbeat_ack；2. 设备 A 收到 sync.record.created 推送，实时更新；3. 断线后按 1s→2s→4s 退避重连，重连后按 last_sync_timestamp 增量补齐 | P0 | Edge-Cloud-Protocol-Specs Section 6；Timeout-Retry-CircuitBreaker Section 7.4 |
| OS-11 | 同步 10 条记录，上传至第 3 条时网络中断（NET-06） | 1. 60s 内恢复网络；2. 观察续传；3. 若 60s 内未恢复再次验证 | 1. 从断点继续（第 4 条开始），不重新上传已成功记录；2. 已成功记录状态为 synced，未上传保持 pending；3. 进度从 30% 继续；4. 60s 未恢复则任务标记"暂停"，待网络恢复后重试 | P0 | GWT 3.2（TC-SYNC-05） |
| OS-12 | 20 条待同步记录，首次上传超时（服务端实际已入库） | 1. 客户端携带同一 X-Idempotency-Key 重试；2. 查询云端记录数 | 1. 重试请求复用同一幂等键；2. 云端重复请求返回首次结果，不重复入库；3. 服务端记录数仍为 20，无重复 | P0 | Edge-Cloud-Protocol-Specs Section 2.2；Timeout-Retry-CircuitBreaker Section 4.3 |
| OS-13 | 本地有 230 条待同步记录 | 1. 触发同步；2. 观察分批行为 | 1. 按每批 100 条分批上传（3 批）；2. 单批请求体 < 1MB；3. 全部上传成功，批次间不产生数据重复或遗漏 | P1 | GWT 5.3（TC-SYNC-14） |

---

## 5. 冲突测试用例

### 5.1 冲突类型与解决策略映射

| 冲突类型 | 检测依据 | 自动解决策略 | 写入 sync_conflicts 字段 |
|----------|----------|--------------|--------------------------|
| `timestamp` | 同用户/同姿势/同日重复记录，completed_at 不同 | Last Write Wins（保留时间戳较新者） | conflict_type = 'timestamp'，resolution_strategy = 'auto_latest' |
| `data_field` | 同 training_id，字段数据不一致 | 完整数据优先（字段完整度高者胜，相同则取时间戳新者） | conflict_type = 'data_field'，resolution_strategy = 'auto_complete' |
| `version` | 本地 pose_version 落后于云端最新版本 | 记录归档为历史版本数据，不参与最新统计 | conflict_type = 'version'，resolution_strategy = 'auto_latest' |
| 数据差异过大 | 匹配度分数差异 > 20%，自动策略无法解决 | 转人工（7 天未解决自动应用时间戳最新优先） | resolution_strategy = 'manual' |

### 5.2 冲突解决流程（ASCII）

```
[云端检测冲突 (sync_conflicts 建记录)]
    │
    ├── 可自动解决 ──▶ [timestamp: LWW / data_field: 完整优先 / version: 归档]
    │                        │
    │                        ▼
    │              [resolution_strategy = auto_*，写入审计日志]
    │
    └── 差异过大 > 20% ──▶ [resolution_strategy = pending → manual]
                              │
                              ▼
                     [客户端 WebSocket 推送 sync.record.conflict]
                              │
                              ▼
                     [用户进入"待解决冲突"列表，并排对比]
                              │
              ┌───────────────┼────────────────┐
              ▼               ▼                ▼
          [保留记录A]     [保留记录B]      [合并数据]
              └───────────────┼────────────────┘
                              ▼
                     [POST /sync/conflicts/{id}/resolve]
                              ▼
                     [写入 resolved_value / resolved_at / resolved_by]
                              ▼
                     [7 天未解决 → 自动应用时间戳最新优先]
```

### 5.3 用例列表

| 用例 ID | 前置条件 | 测试步骤 | 预期结果 | 优先级 | 映射 |
|---------|----------|----------|----------|--------|------|
| OS-14 | 设备 A、B 各离线完成下犬式训练 R1(T1)、R2(T2)，T2 > T1，同一用户 | 1. A、B 先后联网同步；2. 查询云端统计与时间线 | 1. 云端检测 timestamp 冲突；2. 自动 LWW 保留 R2；3. R1 标记"已合并"保留历史；4. 仅 R2 参与最新统计；5. 审计日志记录冲突解决；6. 冲突检测延迟 < 3s | P0 | GWT 4.1（TC-SYNC-08） |
| OS-15 | 设备 A 记录 match_score=82%（完整字段），设备 B 同 training_id 记录 match_score=78%（字段缺失） | 1. 双设备同步；2. 查询最终记录 | 1. 检测 data_field 冲突；2. 完整数据优先，A 记录胜出；3. B 的差异字段并入胜出记录"历史版本"；4. 通知用户存在冲突及解决方式 | P0 | GWT 4.2（TC-SYNC-09） |
| OS-16 | 离线用 v1.0 完成训练 R，同步前云端已升级 v2.0 且关键点数据不一致 | 1. 联网同步；2. 查看统计与历史记录 | 1. 检测 version 冲突；2. R 仍上传但附带版本标识；3. 云端将 v1.0 记录归入历史版本，不参与最新统计；4. 提示"旧版本训练记录已归档"；5. 历史记录可查看 | P1 | GWT 4.3（TC-SYNC-10） |
| OS-17 | 冲突记录为"数据差异过大"（匹配度差 > 20%），自动无法解决 | 1. 进入"待解决冲突"列表；2. 并排对比两条记录；3. 选择保留 A；4. 构造另一冲突不处理 7 天 | 1. 列表正确展示待解决冲突；2. 并排对比字段齐全；3. 选择后立即生效并记录操作日志；4. 7 天未解决自动应用时间戳最新优先 | P1 | GWT 4.4（TC-SYNC-11） |
| OS-18 | 已发生 timestamp、data_field、version 三类冲突各 ≥ 1 条 | 1. 查询 sync_conflicts 表；2. 核对 audit_logs | 1. sync_conflicts 每条记录含 user_id、device_id_a/b、record_id_a/b、conflict_type、conflict_details、resolution_strategy、resolved_at、resolved_by、resolved_value；2. 审计日志 action_type = 'conflict_resolved' 一一对应；3. 无孤儿冲突记录（resolved 但无审计） | P1 | Cloud-Backend-Microservices Section 2.5；Local-Storage-Cache-Architecture Section 3.2 |

---

## 6. 数据一致性验证

### 6.1 用例列表

| 用例 ID | 前置条件 | 测试步骤 | 预期结果 | 优先级 | 映射 |
|---------|----------|----------|----------|--------|------|
| OS-19 | 设备产生 50 条记录并完成同步（NET-01） | 1. 运行端云记录核对脚本（按 record_id + checksum 比对）；2. 输出差异清单 | 1. 端云记录数一致（50 = 50）；2. checksum 全部匹配；3. 差异清单为空 | P0 | GWT 6.3；Local-Storage-Cache-Architecture Section 4.3 |
| OS-20 | 端云各有 ≥ 1000 条记录 | 1. 随机抽样 100 条；2. 比对字段（match_score、duration、completed_at、sync_status） | 1. 抽样字段一致率 100%；2. 任一条不一致即判定测试失败并定位 | P1 | GWT 6.3 |
| OS-21 | 设备 A 完成同步，设备 B 联网 | 1. B 增量下载；2. 比对 A、B 本地状态与统计页面 | 1. 同步后两设备记录集合一致；2. 统计页面（总次数/平均分）一致；3. 本地 sync_status 均 = synced | P0 | GWT 3.1 |
| OS-22 | 用户在设备 A 删除一条已同步训练记录 | 1. A 同步（sync_queue action='delete'）；2. B 增量下载；3. 云端查询 | 1. 云端按 tombstone 标记删除，物理数据保留审计；2. B 通过 deleted_ids 删除本地记录；3. 删除不在其他设备复活 | P1 | Edge-Cloud-Protocol-Specs Section 4.3；Local-Storage-Cache-Architecture Section 3.2 sync_queue |

---

## 7. 异常与边界测试

| 用例 ID | 前置条件 | 测试步骤 | 预期结果 | 优先级 | 映射 |
|---------|----------|----------|----------|--------|------|
| OS-23 | 同步进行中，网络中断（NET-05） | 1. 观察状态；2. 恢复后验证 | 1. 已上传记录不回退（无回滚）；2. 未上传记录保持 pending 下次重试；3. 同步日志记录部分成功结果 | P0 | GWT 6.3（TC-SYNC-17）、GWT 3.2 |
| OS-24 | 云端返回 500/503（错误码 1001/1002） | 1. 触发同步；2. 抓包观察重试 | 1. 网络超时重试 3 次（2s/5s/10s）；2. 服务器错误重试 3 次（10s/30s/60s）；3. 3 次后标记"同步失败"，本地数据不丢失；4. 记录错误日志 | P0 | GWT 3.3（TC-SYNC-06）；Timeout-Retry-CircuitBreaker Section 4.1 |
| OS-25 | 云端返回 400（3001 参数错误）/ 401（2002 token 过期）/ 409（7001 同步冲突） | 1. 分别注入三类响应；2. 观察客户端行为 | 1. 400 不重试，直接失败并提示；2. 401 先刷新 Token 再重试 1 次；3. 409 不自动重试，转入冲突解决流程 | P0 | Timeout-Retry-CircuitBreaker Section 4.1 |
| OS-26 | 设备存储空间 < 100MB（含下载中断场景） | 1. 触发离线包下载；2. 触发同步 | 1. 下载前检查可用空间 ≥ 包大小 × 1.5；2. 不足则提示清理并拒绝下载；3. 训练记录本地写入仍成功（数据库所在分区空间足够） | P1 | User-Story-Offline-PosePack AC-10；Local-Storage-Cache-Architecture Section 5.2 |
| OS-27 | 模拟磁盘写失败（只读文件系统 / 注入 IO 异常） | 1. 训练完成写缓存；2. 观察 | 1. 写入失败提示，不崩溃；2. 内存缓存不更新（Cache-Aside 写策略）；3. 恢复后可重试写入 | P1 | Local-Storage-Cache-Architecture Section 4.2 |
| OS-28 | 设备系统时区设为 UTC+13 / 手动将设备时间拨快 6 小时 | 1. 完成训练并同步；2. 核对云端时间戳 | 1. 训练记录使用标准时间（UTC 毫秒时间戳）而非本地展示时间；2. 同步后云端时间正常，不因时钟漂移产生错误冲突；3. 跨时区设备对账一致 | P1 | GWT 2.1（记录附带时间戳） |
| OS-29 | 本地缓存 100 条记录，单批构造 100 条一次性上传 | 1. 触发同步；2. 观察服务端处理 | 1. 单批 100 条正常入库；2. 请求体 < 1MB；3. 超限请求被拒绝并提示分批 | P1 | GWT 5.3（TC-SYNC-14） |

---

## 8. 性能与可靠性测试

| 用例 ID | 前置条件 | 测试步骤 | 预期结果 | 优先级 | 映射 |
|---------|----------|----------|----------|--------|------|
| OS-30 | Wi-Fi（NET-01）下 100 条记录待同步 | 1. 触发同步并计时 | 1. 同步 P99 < 500ms（单条）；2. 单条同步延迟 Wi-Fi < 500ms、4G < 2s；3. 100 条总耗时合理（批处理） | P0 | Cloud-API-P99-Latency-SLA Section 3.1；GWT 8 |
| OS-31 | 弱网（NET-04）下同步持续失败 | 1. 观察重试时序与抖动 | 1. 指数退避 + 全抖动：离线队列退避基数 5s、乘数 2.0、抖动因子 0.5、最大 80s；2. 最大重试 5 次；3. 重试请求时间打散，无同步尖峰；4. 超限进入次日重放窗口 | P0 | Timeout-Retry-CircuitBreaker Section 4.2、4.4 |
| OS-32 | 缓存队列持续积压至 100 条上限 | 1. 继续产生训练记录；2. 观察队列行为 | 1. 达上限触发"请联网同步"提示；2. 队列不溢出、不丢弃旧数据；3. 联网后按 FIFO（时间戳序）清空队列 | P1 | GWT 2.2（TC-SYNC-02）；User-Story-Offline-PosePack NFR-13 |
| OS-33 | 离线 3 天后恢复网络（NET-01） | 1. 恢复网络计时；2. 观察收敛 | 1. 网络恢复后 10s 内触发同步；2. 全量补同步 + 增量下载在可接受时间内收敛（< 5 分钟后台自动）；3. 收敛后端云状态一致 | P1 | GWT 3.1；User-Story-Offline-PosePack NFR-15 |

---

## 9. 测试执行与报告

### 9.1 执行策略

| 层级 | 执行方式 | 覆盖用例 | 时机 |
|------|----------|----------|------|
| **L1 自动化冒烟** | CI 集成（跑核心用例 OS-01/04/08/12/14/19） | P0 主干 | 每次构建 |
| **L2 自动化回归** | 真机 + Mock 服务全量自动化 | 全部可自动化用例 | 每日 / 发版前 |
| **L3 人工探索** | 真机双设备、弱网、切网等真实场景 | OS-03/05/10/17/28 等 | 每周 / 发版前 |
| **L4 专项** | 性能与可靠性（OS-30~33） | 性能类 | 发布门禁前 |

### 9.2 缺陷管理与发布门禁

| 缺陷等级 | 定义 | 门禁要求 |
|----------|------|----------|
| **S0 阻断** | 离线数据丢失、同步后数据不一致、冲突解决错误 | 必须修复，零残留 |
| **S1 严重** | 核心同步功能不可用、崩溃、P99 不达标 | 必须修复（可豁免需书面批准） |
| **S2 一般** | 提示文案、进度显示、非核心字段异常 | 发版后 2 周内修复 |
| **S3 建议** | 体验优化 | 可排期 |

**发布门禁（Release Gate）**：P0 用例全部通过、S0/S1 缺陷清零、端云对账（OS-19/20）一致率 100%、同步 P99 < 500ms 达标，方可进入发布流程。

### 9.3 测试报告要素

| 报告项 | 内容 |
|--------|------|
| 执行统计 | 用例总数/通过/失败/阻塞，通过率 |
| 缺陷清单 | 缺陷 ID、等级、关联用例、状态、责任人 |
| 性能数据 | 同步 P99/P95、触发延迟、重试次数分布 |
| 冲突数据 | 各冲突类型发生次数、自动/手动解决比例、未解决滞留 |
| 结论 | 门禁判定（通过/有条件通过/拒绝） |

---

## 10. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建，定义离线/同步/冲突/一致性/异常/性能测试方案 | QA Team |

---

*本文档是 SmartPose 离线同步与冲突处理的测试权威定义，离线功能验收标准请参考 [GWT-Offline-Sync-Engine](../01-PROD/GWT-Offline-Sync-Engine.md) Section 2（离线训练数据缓存）和 Section 3（网络恢复与自动同步），离线包需求请参考 [User-Story-Offline-PosePack](../01-PROD/User-Story-Offline-PosePack.md) Section 2.1（功能验收标准），同步 API 契约请参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 4.3（同步 API）和 Section 6（WebSocket 心跳），冲突解决策略请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.5（数据同步服务），端侧重试策略请参考 [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) Section 4.1~4.4（重试策略），性能目标请参考 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1（同步 API P99 < 500ms）。*
