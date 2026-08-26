# SmartPose - 架构设计：端云通信协议规范

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) — Section 2 (管道阶段详细设计), Section 5.1 (桥接接口)
- [Cloud-Backend-Microservices](./Cloud-Backend-Microservices.md) — Section 2.1 (API Gateway), Section 2.3 (姿势库服务), Section 2.5 (数据同步服务)
- [Privacy-OnDevice-Camera-Policy](../05-QUAL/Privacy-OnDevice-Camera-Policy.md) — Section 3.1 (本地数据处理原则), Section 4.2 (数据不上传保证)
- [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) — Section 3.1 (下载超时配置), Section 4.1 (重试策略)
- [OAuth2-JWT-Authentication-RBAC](../05-QUAL/OAuth2-JWT-Authentication-RBAC.md) — Section 4.1 (JWT认证流程), Section 4.2 (API鉴权要求)
- [Data-Flow-And-State-Topology](./Data-Flow-And-State-Topology.md) — Section 5.1 (云端数据流), Section 6.1 (端云同步拓扑)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 移动端与云端后端之间的通信协议规范，包括：
- API 设计规范与命名约定
- 请求/响应数据格式
- 认证与授权机制
- 错误码体系
- 同步与离线协议
- 文件上传/下载协议
- 实时通信协议

### 1.2 核心原则

| 原则 | 说明 |
|------|------|
| **HTTPS 强制** | 所有通信通过 TLS 1.2+ 加密，证书固定 (Certificate Pinning) |
| **版本化管理** | API 路径包含版本号 (如 `/api/v1/`)，支持多版本共存 |
| **JSON 标准** | 请求/响应使用 JSON 格式，字段采用 camelCase 命名 |
| **幂等性设计** | 写操作支持幂等键 (Idempotency Key)，防止重复提交 |
| **数据最小化** | 仅传输必要数据，原始视频流永不上传 |
| **向后兼容** | 新增字段不破坏旧客户端解析能力 |

---

## 2. 通用协议规范

### 2.1 基础 URL 结构

```
生产环境:   https://api.smartpose.com
预发布环境: https://api-staging.smartpose.com
开发环境:   https://api-dev.smartpose.com

API 路径格式: {BASE_URL}/api/v{version}/{resource}
示例: https://api.smartpose.com/api/v1/poses/123
```

### 2.2 HTTP 标准头

| Header | 格式 | 必填 | 说明 |
|--------|------|------|------|
| `Content-Type` | `application/json` | 是 (POST/PUT/PATCH) | 请求体格式 |
| `Accept` | `application/json` | 是 | 期望响应格式 |
| `Authorization` | `Bearer {jwt_token}` | 是 (需认证接口) | JWT 认证令牌 |
| `X-API-Key` | `{api_key}` | 否 | 公开 API 的客户端标识 |
| `X-Idempotency-Key` | `{uuid}` | 否 (写操作推荐) | 幂等键，防止重复 |
| `X-Device-ID` | `{device_id}` | 是 | 设备唯一标识 |
| `X-App-Version` | `{version}` | 是 | 应用版本号 |
| `X-Platform` | `ios` / `android` | 是 | 平台标识 |
| `Accept-Language` | `zh-CN,en-US;q=0.9` | 否 | 语言偏好 |
| `User-Agent` | `SmartPose/1.0.0 (iOS 16.0)` | 是 | 客户端标识 |

### 2.3 通用响应格式

**成功响应** (HTTP 2xx):

```json
{
  "code": 200,
  "message": "success",
  "data": {
    // 业务数据
  },
  "timestamp": 1724256000000,
  "request_id": "req_abc123",
  "pagination": {  // 分页接口返回
    "page": 1,
    "limit": 20,
    "total": 100,
    "total_pages": 5
  }
}
```

**错误响应** (HTTP 4xx/5xx):

```json
{
  "code": 4001,
  "message": "姿势名称不能为空",
  "error_type": "validation_error",
  "details": {
    "field": "name",
    "constraint": "required"
  },
  "request_id": "req_abc123",
  "timestamp": 1724256000000
}
```

### 2.4 标准错误码体系

| 错误码范围 | 类别 | 说明 |
|-----------|------|------|
| **1xxx** | 系统错误 | 服务器内部错误、服务不可用 |
| **2xxx** | 认证错误 | Token 无效、权限不足 |
| **3xxx** | 请求错误 | 参数校验失败、格式错误 |
| **4xxx** | 资源错误 | 资源不存在、冲突、已删除 |
| **5xxx** | 业务错误 | 业务规则校验失败 |
| **6xxx** | 支付错误 | 支付失败、退款异常 |
| **7xxx** | 同步错误 | 冲突、版本过时 |

**详细错误码表**:

| 错误码 | 名称 | HTTP 状态码 | 说明 |
|--------|------|-------------|------|
| 1000 | `internal_server_error` | 500 | 服务器内部错误 |
| 1001 | `service_unavailable` | 503 | 服务暂时不可用 |
| 1002 | `upstream_timeout` | 504 | 上游服务超时 |
| 2001 | `invalid_token` | 401 | JWT Token 无效 |
| 2002 | `token_expired` | 401 | JWT Token 已过期 |
| 2003 | `refresh_token_expired` | 401 | Refresh Token 已过期 |
| 2004 | `insufficient_permission` | 403 | 权限不足 |
| 2005 | `account_suspended` | 403 | 账户已被暂停 |
| 3001 | `validation_error` | 400 | 参数校验失败 |
| 3002 | `invalid_json` | 400 | 无效的 JSON 格式 |
| 3003 | `missing_field` | 400 | 缺少必填字段 |
| 3004 | `invalid_field_format` | 400 | 字段格式无效 |
| 4001 | `resource_not_found` | 404 | 资源不存在 |
| 4002 | `resource_conflict` | 409 | 资源冲突 (如名称重复) |
| 4003 | `resource_deleted` | 410 | 资源已删除 |
| 4004 | `version_conflict` | 409 | 版本冲突 (乐观锁) |
| 5001 | `pose_not_offline_compatible` | 400 | 姿势不支持离线包 |
| 5002 | `offline_package_download_failed` | 500 | 离线包下载失败 |
| 5003 | `marketplace_not_available` | 400 | 姿势不在市场中 |
| 6001 | `payment_failed` | 400 | 支付失败 |
| 6002 | `refund_not_allowed` | 400 | 不允许退款 (超时) |
| 6003 | `insufficient_balance` | 400 | 创作者余额不足 |
| 7001 | `sync_conflict` | 409 | 同步冲突 |
| 7002 | `sync_version_stale` | 400 | 本地版本过时 |
| 7003 | `sync_record_corrupted` | 400 | 训练记录损坏 |

---

## 3. 认证协议

### 3.1 JWT 认证流程

```
[客户端]                                    [认证服务]
    │                                            │
    │  1. POST /auth/login                       │
    │     { email, password }                    │
    │────────────────────────────────────────────▶│
    │                                            │
    │  2. 验证凭证 → 生成 JWT                    │
    │                                            │
    │  3. 返回 { access_token, refresh_token }   │
    │◀────────────────────────────────────────────│
    │                                            │
    │  4. 后续请求携带 Authorization: Bearer     │
    │────────────────────────────────────────────▶│
    │                                            │
    │  5. Token 过期 (401)                       │
    │◀────────────────────────────────────────────│
    │                                            │
    │  6. POST /auth/refresh                     │
    │     { refresh_token }                      │
    │────────────────────────────────────────────▶│
    │                                            │
    │  7. 返回新的 { access_token }              │
    │◀────────────────────────────────────────────│
    │                                            │
```

### 3.2 JWT Token 格式

```json
{
  "header": {
    "alg": "RS256",
    "typ": "JWT"
  },
  "payload": {
    "sub": "user_123456",
    "email": "user@example.com",
    "roles": ["ROLE_USER", "ROLE_CREATOR"],
    "permissions": ["pose:read", "pose:create", "market:buy"],
    "iat": 1724256000,
    "exp": 1724259600,  // 1 小时过期
    "iss": "smartpose-auth",
    "aud": "smartpose-api",
    "jti": "jwt_abc123"
  },
  "signature": "..."
}
```

### 3.3 刷新令牌 (Refresh Token)

| 属性 | 值 |
|------|-----|
| **有效期** | 30 天 |
| **存储位置** | 客户端安全存储 (Keychain / Keystore) |
| **刷新端点** | `POST /api/v1/auth/refresh` |
| **刷新策略** | Token 过期前 5 分钟自动刷新 |

---

## 4. 资源 API 规范

### 4.1 姿势库 API

#### GET /api/v1/poses — 查询姿势列表

**请求参数** (Query):

| 参数 | 类型 | 必填 | 说明 |
|------|------|------|------|
| `page` | integer | 否 | 页码，默认 1 |
| `limit` | integer | 否 | 每页数量，默认 20，最大 100 |
| `type` | string | 否 | 姿势类型: `yoga`, `fitness`, `rehabilitation`, `dance` |
| `difficulty` | integer | 否 | 难度 1-5 |
| `status` | string | 否 | `published`, `draft`, `reviewing` (管理员) |
| `is_offline` | boolean | 否 | 仅返回已下载的离线包 |
| `keyword` | string | 否 | 搜索关键词 (名称/标签) |
| `sort_by` | string | 否 | `created_at`, `view_count`, `usage_count` |
| `sort_order` | string | 否 | `asc`, `desc` (默认 `desc`) |

**响应示例**:

```json
{
  "code": 200,
  "message": "success",
  "data": {
    "poses": [
      {
        "pose_id": "pose_001",
        "name": "下犬式",
        "name_localized": { "zh": "下犬式", "en": "Downward Dog" },
        "type": "yoga",
        "difficulty": 3,
        "duration_seconds": 45,
        "tags": ["flexibility", "full_body"],
        "status": "published",
        "version": "2.1.0",
        "is_offline": true,
        "is_marketplace": false,
        "thumbnail_url": "https://cdn.smartpose.com/thumbnails/pose_001.jpg",
        "view_count": 15234,
        "usage_count": 8923,
        "created_at": 1724256000000,
        "updated_at": 1724256000000
      }
    ],
    "pagination": {
      "page": 1,
      "limit": 20,
      "total": 100,
      "total_pages": 5
    }
  },
  "timestamp": 1724256000000,
  "request_id": "req_abc123"
}
```

#### GET /api/v1/poses/{id} — 获取姿势详情

**请求参数** (Path):

| 参数 | 类型 | 必填 | 说明 |
|------|------|------|------|
| `id` | string (UUID) | 是 | 姿势唯一标识 |

**响应示例**:

```json
{
  "code": 200,
  "message": "success",
  "data": {
    "pose_id": "pose_001",
    "name": "下犬式",
    "name_localized": { "zh": "下犬式", "en": "Downward Dog" },
    "description": "下犬式是一个全身伸展的瑜伽体式...",
    "description_localized": { "zh": "...", "en": "..." },
    "type": "yoga",
    "category": "standing",
    "difficulty": 3,
    "duration_seconds": 45,
    "target_muscles": ["shoulder", "hamstring", "spine"],
    "tags": ["flexibility", "full_body"],
    "version": "2.1.0",
    "status": "published",
    "keypoint_data": {
      "keypoints": [
        { "id": 0, "name": "nose", "x": 0.50, "y": 0.15, "z": 0.00 },
        { "id": 1, "name": "left_eye", "x": 0.47, "y": 0.13, "z": 0.01 }
      ],
      "angle_constraints": [
        { "joint": "left_elbow", "min_angle": 150, "max_angle": 180 }
      ],
      "tolerance": { "position_tolerance": 0.08, "angle_tolerance": 10.0 }
    },
    "assets": {
      "thumbnail_url": "https://cdn.smartpose.com/thumbnails/pose_001.jpg",
      "preview_image_url": "https://cdn.smartpose.com/previews/pose_001.jpg",
      "guide_video_url": "https://cdn.smartpose.com/videos/pose_001.mp4",
      "audio_guides": {
        "zh": "https://cdn.smartpose.com/audio/pose_001_zh.mp3",
        "en": "https://cdn.smartpose.com/audio/pose_001_en.mp3"
      }
    },
    "instructions": {
      "steps": [
        { "step": 1, "text": "双手与肩同宽放在垫子上", "duration_seconds": 5 }
      ],
      "breath_guide": "吸气时伸展脊柱，呼气时脚跟下压",
      "common_mistakes": [
        { "mistake": "背部拱起", "fix": "微屈膝盖，延长脊柱" }
      ]
    },
    "marketplace_info": {
      "is_marketplace": false,
      "price": null
    },
    "creator": {
      "creator_id": "user_admin_001",
      "display_name": "SmartPose官方"
    },
    "stats": {
      "view_count": 15234,
      "usage_count": 8923,
      "average_match_score": 76.5
    },
    "offline_info": {
      "is_offline": true,
      "package_size_bytes": 14800000,
      "downloaded_at": 1724256000000
    },
    "created_at": 1724256000000,
    "updated_at": 1724256000000
  },
  "timestamp": 1724256000000,
  "request_id": "req_abc123"
}
```

#### POST /api/v1/poses — 创建姿势 (草稿)

**请求体**:

```json
{
  "name": "下犬式",
  "name_localized": { "zh": "下犬式", "en": "Downward Dog" },
  "description": "下犬式是一个全身伸展的瑜伽体式...",
  "description_localized": { "zh": "...", "en": "..." },
  "type": "yoga",
  "category": "standing",
  "difficulty": 3,
  "duration_seconds": 45,
  "target_muscles": ["shoulder", "hamstring", "spine"],
  "tags": ["flexibility", "full_body"],
  "keypoint_data": {
    "keypoints": [
      { "id": 0, "name": "nose", "x": 0.50, "y": 0.15, "z": 0.00 }
    ],
    "angle_constraints": [
      { "joint": "left_elbow", "min_angle": 150, "max_angle": 180 }
    ],
    "tolerance": { "position_tolerance": 0.08, "angle_tolerance": 10.0 }
  },
  "is_marketplace": false,
  "price": null
}
```

**响应**: 返回创建的姿势详情 (同 GET /poses/{id})

### 4.2 市场 API

#### GET /api/v1/market/poses — 市场首页

**请求参数** (Query):

| 参数 | 类型 | 必填 | 说明 |
|------|------|------|------|
| `page` | integer | 否 | 页码，默认 1 |
| `limit` | integer | 否 | 每页数量，默认 20 |
| `category` | string | 否 | `trending`, `new`, `recommended`, `free`, `paid` |
| `type` | string | 否 | `yoga`, `fitness`, `rehabilitation`, `dance` |
| `min_price` | number | 否 | 最低价格 |
| `max_price` | number | 否 | 最高价格 |
| `min_rating` | number | 否 | 最低评分 1-5 |
| `keyword` | string | 否 | 搜索关键词 |

**响应示例**:

```json
{
  "code": 200,
  "message": "success",
  "data": {
    "poses": [
      {
        "pose_id": "pose_123",
        "name": "瑜伽肩颈舒缓序列",
        "type": "yoga",
        "difficulty": 3,
        "thumbnail_url": "https://cdn.smartpose.com/market/pose_123_thumb.jpg",
        "price": 4.99,
        "currency": "USD",
        "is_free": false,
        "average_rating": 4.8,
        "total_reviews": 128,
        "sales_count": 342,
        "creator": {
          "creator_id": "user_creator_001",
          "display_name": "瑜伽导师王芳",
          "avatar_url": "https://cdn.smartpose.com/avatars/creator_001.jpg"
        },
        "preview_available": true
      }
    ],
    "pagination": {
      "page": 1,
      "limit": 20,
      "total": 100,
      "total_pages": 5
    }
  },
  "timestamp": 1724256000000,
  "request_id": "req_abc123"
}
```

#### POST /api/v1/market/poses/{id}/purchase — 购买姿势

**请求参数** (Path + Body):

| 参数 | 类型 | 必填 | 说明 |
|------|------|------|------|
| `id` | string (UUID) | 是 | 姿势标识 |
| `payment_method` | string | 是 | `apple_pay`, `google_pay`, `credit_card`, `paypal` |
| `payment_token` | string | 是 | 支付网关返回的支付令牌 |
| `idempotency_key` | string | 推荐 | 幂等键 (Header) |

**响应示例**:

```json
{
  "code": 200,
  "message": "success",
  "data": {
    "order_id": "ord_20260821_001",
    "order_number": "ORD-20260821-001",
    "pose_id": "pose_123",
    "price": 4.99,
    "currency": "USD",
    "platform_fee": 1.50,
    "creator_earnings": 3.49,
    "payment_status": "completed",
    "order_status": "completed",
    "created_at": 1724256000000,
    "completed_at": 1724256005000,
    "expires_at": 1724860800000  // 7天退款窗口
  },
  "timestamp": 1724256000000,
  "request_id": "req_abc123"
}
```

### 4.3 同步 API

#### POST /api/v1/sync/upload — 批量上传训练记录

**请求体**:

```json
{
  "device_id": "device_abc123",
  "last_sync_timestamp": 1724250000000,
  "records": [
    {
      "record_id": "rec_20260821_001",
      "pose_id": "pose_001",
      "pose_version": "2.1.0",
      "match_score": 87,
      "match_history": [45, 62, 78, 85, 87, 90, 88, 87],
      "duration_seconds": 45,
      "started_at": 1724256000000,
      "completed_at": 1724256045000,
      "training_type": "single_pose",
      "keypoint_snapshot": {
        "keypoints": [[0.50, 0.15, 0.00], [0.47, 0.13, 0.01]]
      },
      "deviation_analysis": {
        "max_deviation_keypoint": "left_elbow",
        "max_deviation_value": 0.12,
        "deviation_count": 3
      },
      "checksum": "sha256:a1b2c3d4..."
    }
  ]
}
```

**响应示例**:

```json
{
  "code": 200,
  "message": "success",
  "data": {
    "accepted_count": 1,
    "rejected_count": 0,
    "conflicts": [],
    "server_timestamp": 1724256050000
  },
  "timestamp": 1724256000000,
  "request_id": "req_abc123"
}
```

#### GET /api/v1/sync/download — 下载增量更新

**请求参数** (Query):

| 参数 | 类型 | 必填 | 说明 |
|------|------|------|------|
| `since_timestamp` | integer | 是 | 上次同步时间戳 |
| `limit` | integer | 否 | 最大返回数量，默认 100 |

**响应示例**:

```json
{
  "code": 200,
  "message": "success",
  "data": {
    "records": [
      {
        "record_id": "rec_20260820_001",
        "pose_id": "pose_002",
        "match_score": 92,
        "duration_seconds": 60,
        "completed_at": 1724169600000,
        "operation": "create"
      }
    ],
    "deleted_ids": ["rec_20260819_001"],
    "new_timestamp": 1724256050000,
    "has_more": false
  },
  "timestamp": 1724256000000,
  "request_id": "req_abc123"
}
```

---

## 5. 文件上传/下载协议

### 5.1 离线包下载

**端点**: `GET /api/v1/poses/{id}/offline-pack`

**响应**:

```json
{
  "code": 200,
  "message": "success",
  "data": {
    "download_url": "https://cdn.smartpose.com/packages/pose_001_v2.1.0.zip",
    "expires_in": 3600,  // 秒
    "package_size_bytes": 14800000,
    "checksum": "sha256:3f7e8a9b...",
    "manifest": {
      "pose_id": "pose_001",
      "version": "2.1.0",
      "files": [
        { "path": "pose_model.tflite", "size": 8500000, "checksum": "sha256:..." },
        { "path": "pose_data.json", "size": 12000, "checksum": "sha256:..." },
        { "path": "metadata.json", "size": 8000, "checksum": "sha256:..." }
      ]
    }
  },
  "timestamp": 1724256000000,
  "request_id": "req_abc123"
}
```

### 5.2 文件上传 (姿势资产)

**端点**: `POST /api/v1/poses/{id}/assets`

**请求体**: `multipart/form-data`

| 字段 | 类型 | 必填 | 说明 |
|------|------|------|------|
| `asset_type` | string | 是 | `thumbnail`, `preview_image`, `guide_video`, `audio_guide`, `model_file` |
| `language` | string | 否 | 音频文件的语言代码 |
| `file` | file | 是 | 上传的文件 |
| `metadata` | JSON | 否 | 文件元数据 (如尺寸、时长) |

**响应示例**:

```json
{
  "code": 200,
  "message": "success",
  "data": {
    "asset_id": "asset_001",
    "asset_type": "thumbnail",
    "file_url": "https://cdn.smartpose.com/assets/pose_001_thumb_v2.jpg",
    "file_size": 45000,
    "uploaded_at": 1724256000000
  },
  "timestamp": 1724256000000,
  "request_id": "req_abc123"
}
```

---

## 6. 实时通信协议 (WebSocket)

### 6.1 连接建立

**端点**: `wss://api.smartpose.com/ws/sync?token={jwt_token}`

**连接成功响应**:

```json
{
  "type": "connection_established",
  "data": {
    "user_id": "user_001",
    "device_id": "device_abc123",
    "session_id": "ws_session_001",
    "heartbeat_interval_seconds": 30
  }
}
```

### 6.2 消息格式

```json
{
  "type": "message_type",  // 消息类型
  "id": "msg_abc123",      // 消息唯一标识
  "timestamp": 1724256000000,
  "data": {
    // 业务数据
  }
}
```

### 6.3 消息类型

| 消息类型 | 方向 | 说明 |
|----------|------|------|
| `heartbeat` | 双向 | 心跳保活 |
| `sync.record.created` | 服务端→客户端 | 新训练记录到达 |
| `sync.record.conflict` | 服务端→客户端 | 检测到同步冲突 |
| `sync.conflict.resolved` | 客户端→服务端 | 冲突已解决 |
| `market.order.updated` | 服务端→客户端 | 订单状态更新 |
| `notification` | 服务端→客户端 | 推送通知 |

### 6.4 心跳保活

**客户端发送** (每 30 秒):

```json
{
  "type": "heartbeat",
  "id": "hb_001",
  "timestamp": 1724256000000
}
```

**服务端响应**:

```json
{
  "type": "heartbeat_ack",
  "id": "hb_001",
  "timestamp": 1724256000000
}
```

---

## 7. 数据压缩与优化

### 7.1 请求/响应压缩

| 压缩方式 | 使用场景 | 说明 |
|----------|----------|------|
| **GZIP** | 大响应体 (> 10KB) | 服务器自动压缩，客户端请求头 `Accept-Encoding: gzip` |
| **JSON 压缩** | 同步请求 | 训练记录中的 `keypoint_snapshot` 压缩存储 |

### 7.2 数据精简策略

| 策略 | 实施方式 | 节省带宽 |
|------|----------|----------|
| **字段筛选** | 使用 `fields` 参数只返回需要的字段 | 30-50% |
| **增量同步** | 仅传输变更数据 | 80-90% |
| **批处理** | 合并多个请求为批量请求 | 40-60% |
| **缓存策略** | ETag / If-Modified-Since | 100% (未变更时) |

---

## 8. API 变更管理

### 8.1 版本策略

| 版本类型 | 说明 | 示例 |
|----------|------|------|
| **主版本** | 不兼容的 API 变更 | `/api/v2/` |
| **次版本** | 向后兼容的新增功能 | 新增字段、新增端点 |
| **补丁版本** | Bug 修复 | 不影响 API 契约 |

### 8.2 废弃策略

| 阶段 | 说明 | 时间线 |
|------|------|--------|
| **已废弃** | 接口仍然可用，但返回 `Deprecation` 头 | 至少 3 个月 |
| **移除** | 接口不再可用，返回 410 Gone | 废弃后 3 个月 |

**废弃通知头**:

```
Deprecation: true
Sunset: Wed, 21 Aug 2025 00:00:00 GMT
Link: <https://api.smartpose.com/docs/v2>; rel="deprecation"; type="text/html"
```

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 端云通信协议的核心规范文档，端侧 AI 架构请参考 [Edge-AI-Pipeline-Architecture](./Edge-AI-Pipeline-Architecture.md) Section 2（管道阶段详细设计）和 Section 5.1（桥接接口），云端服务架构请参考 [Cloud-Backend-Microservices](./Cloud-Backend-Microservices.md) Section 2.1（API Gateway）和 Section 2.3（姿势库服务），认证机制请参考 [OAuth2-JWT-Authentication-RBAC](../05-QUAL/OAuth2-JWT-Authentication-RBAC.md) Section 4.1（JWT认证流程）和 Section 4.2（API鉴权要求），超时重试策略请参考 [Timeout-Retry-CircuitBreaker](../04-OPER/Timeout-Retry-CircuitBreaker.md) Section 3.1（下载超时配置）和 Section 4.1（重试策略），隐私原则请参考 [Privacy-OnDevice-Camera-Policy](../05-QUAL/Privacy-OnDevice-Camera-Policy.md) Section 3.1（本地数据处理原则）和 Section 4.2（数据不上传保证）。*