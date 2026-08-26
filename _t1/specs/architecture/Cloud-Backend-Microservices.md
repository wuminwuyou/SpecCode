# SmartPose - 架构设计：云端后端微服务

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [User-Story-Pose-Management](./User-Story-Pose-Management.md) — Section 3.1 (功能验收标准), Section 4.1 (姿势完整数据模型), Section 5.1 (姿势生命周期)
- [User-Story-Marketplace](./User-Story-Marketplace.md) — Section 3.1 (创作者端验收标准), Section 3.2 (消费者端验收标准), Section 4.2 (交易订单模型), Section 4.3 (提现记录模型)
- [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) — Section 3.1 (K8s资源限制), Section 4.2 (各微服务资源配置)
- [Memory-And-GC-Tuning](../04-OPER/Memory-And-GC-Tuning.md) — Section 3.1 (JVM堆内存配置), Section 4.2 (GC调优策略)
- [Edge-Cloud-Protocol-Specs](./Edge-Cloud-Protocol-Specs.md) — Section 5.1 (API端点设计), Section 5.2 (请求/响应格式)
- [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) — Section 3.1 (各API延迟目标), Section 4.2 (慢查询优化)
- [OAuth2-JWT-Authentication-RBAC](../05-QUAL/OAuth2-JWT-Authentication-RBAC.md) — Section 3.1 (角色权限矩阵), Section 4.1 (JWT认证流程)
- [Data-Flow-And-State-Topology](./Data-Flow-And-State-Topology.md) — Section 5.1 (云端数据流), Section 5.2 (跨服务状态同步)
- [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) — Section 3.1 (多AZ部署), Section 4.2 (故障恢复时间目标)

---

## 1. 架构概述

### 1.1 架构定位

云端后端微服务是 SmartPose 系统的"业务中枢和内容引擎"，负责：
- 姿势库内容的集中管理与分发
- 用户认证、授权与账户管理
- 姿势市场交易与创作者结算
- 训练数据的聚合分析与洞察
- 跨设备数据同步与冲突协调

### 1.2 架构原则

| 原则 | 说明 |
|------|------|
| **微服务边界清晰** | 按业务能力划分服务边界，每个服务有独立的数据存储和部署单元 |
| **API优先设计** | 所有服务能力通过RESTful API暴露，版本化管理 |
| **事件驱动** | 跨服务通信优先使用异步事件，降低耦合度 |
| **数据最终一致性** | 跨服务事务采用Saga模式，保证最终一致性而非强一致性 |
| **可观测性内置** | 所有服务集成日志、指标、链路追踪三大支柱 |
| **水平扩展** | 无状态服务设计，支持K8s HPA自动扩缩容 |

### 1.3 微服务全景图

```
┌─────────────────────────────────────────────────────────────────────────────────────┐
│                              客户端层 (Mobile App)                                  │
│                           React Native + 端侧AI引擎                                 │
└─────────────────────────────────────────────────────────────────────────────────────┘
                                          │
                                          ▼
                              ┌───────────────────────┐
                              │   API Gateway         │
                              │   (Kong / Spring Cloud│
                              │    Gateway)           │
                              └───────────────────────┘
                                          │
         ┌────────────────────────────────┼────────────────────────────────┐
         │                                │                                │
         ▼                                ▼                                ▼
┌─────────────────┐          ┌─────────────────┐          ┌─────────────────┐
│  认证与用户服务   │          │  姿势库服务      │          │  市场交易服务    │
│  (Auth Service) │          │  (Pose Service) │          │ (Market Service)│
├─────────────────┤          ├─────────────────┤          ├─────────────────┤
│ - 用户注册/登录  │          │ - 姿势CRUD      │          │ - 姿势上架/下架  │
│ - JWT签发/刷新  │          │ - 姿势版本管理   │          │ - 订单管理      │
│ - RBAC权限控制  │          │ - 姿势搜索/过滤  │          │ - 支付回调      │
│ - 创作者申请审核 │          │ - 离线包生成    │          │ - 退款处理      │
└─────────────────┘          └─────────────────┘          └─────────────────┘
         │                                │                                │
         ▼                                ▼                                ▼
┌─────────────────┐          ┌─────────────────┐          ┌─────────────────┐
│   用户数据库     │          │   姿势数据库     │          │   交易数据库     │
│   (PostgreSQL)  │          │   (PostgreSQL)  │          │   (PostgreSQL)  │
└─────────────────┘          └─────────────────┘          └─────────────────┘
         │                                │                                │
         └────────────────────────────────┼────────────────────────────────┘
                                          │
         ┌────────────────────────────────┼────────────────────────────────┐
         │                                │                                │
         ▼                                ▼                                ▼
┌─────────────────┐          ┌─────────────────┐          ┌─────────────────┐
│  数据同步服务    │          │  分析洞察服务    │          │  通知服务        │
│  (Sync Service) │          │ (Analytics Svc) │          │(Notification Svc)│
├─────────────────┤          ├─────────────────┤          ├─────────────────┤
│ - 训练记录同步   │          │ - 用户训练分析   │          │ - 推送通知       │
│ - 冲突检测/解决  │          │ - 姿势热门排行   │          │ - 邮件通知       │
│ - 离线数据合并   │          │ - 创作者报表     │          │ - 应用内消息     │
│ - 跨设备协调    │          │ - 平台运营看板   │          │ - 事件触发      │
└─────────────────┘          └─────────────────┘          └─────────────────┘
         │                                │                                │
         ▼                                ▼                                ▼
┌─────────────────┐          ┌─────────────────┐          ┌─────────────────┐
│   同步数据库     │          │  分析数据库      │          │  消息队列       │
│   (PostgreSQL)  │          │ (ClickHouse/    │          │  (RabbitMQ/    │
│                 │          │  TimescaleDB)   │          │   Kafka)       │
└─────────────────┘          └─────────────────┘          └─────────────────┘

                              ┌─────────────────────────────────────────────┐
                              │              共享基础设施层                   │
                              ├─────────────────────────────────────────────┤
                              │  Redis (缓存)  │  MinIO/S3 (对象存储)       │
                              │  Elasticsearch │  Prometheus + Grafana     │
                              │  (全文搜索)   │  (可观测性)                │
                              └─────────────────────────────────────────────┘
```

---

## 2. 微服务详细设计

### 2.1 API Gateway (统一网关)

| 属性 | 设计决策 |
|------|----------|
| **技术选型** | Spring Cloud Gateway (Kong 备选) |
| **核心职责** | 路由转发、认证鉴权、限流熔断、请求日志 |
| **路由策略** | 基于路径前缀路由到各微服务 |
| **认证策略** | JWT Token 验证 (除公开接口外) |
| **限流策略** | 令牌桶算法，每用户 100 req/min，全局限流 10000 req/min |
| **超时配置** | 连接超时 3s，读取超时 10s (大文件上传除外) |

**路由映射表**：

| 路径前缀 | 目标服务 | 认证要求 | 速率限制 |
|----------|----------|----------|----------|
| `/api/v1/auth/**` | 认证服务 | 公开 (部分需认证) | 20 req/min (登录) |
| `/api/v1/users/**` | 用户服务 | JWT Required | 100 req/min |
| `/api/v1/poses/**` | 姿势库服务 | JWT Required (读取可放宽) | 200 req/min |
| `/api/v1/market/**` | 市场交易服务 | JWT Required | 100 req/min |
| `/api/v1/sync/**` | 数据同步服务 | JWT Required | 50 req/min |
| `/api/v1/analytics/**` | 分析洞察服务 | JWT Required (管理员) | 20 req/min |
| `/api/v1/notifications/**` | 通知服务 | JWT Required | 100 req/min |
| `/api/v1/admin/**` | 管理后台API | JWT Required + 管理员角色 | 50 req/min |

### 2.2 认证与用户服务 (Auth & User Service)

| 属性 | 设计决策 |
|------|----------|
| **技术选型** | Spring Boot 3.x + Spring Security + JWT |
| **核心职责** | 用户注册/登录、JWT签发/刷新、RBAC权限管理、创作者申请审核 |
| **数据存储** | PostgreSQL (用户表、角色表、权限表、创作者申请表) |
| **缓存策略** | Redis缓存用户Session (TTL 24h) |

**核心数据模型**：

```sql
-- 用户表
CREATE TABLE users (
  user_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  email VARCHAR(255) UNIQUE NOT NULL,
  password_hash VARCHAR(255) NOT NULL,
  display_name VARCHAR(100),
  user_type VARCHAR(20) DEFAULT 'regular', -- 'regular' | 'creator' | 'admin'
  status VARCHAR(20) DEFAULT 'active',     -- 'active' | 'suspended' | 'deleted'
  email_verified BOOLEAN DEFAULT FALSE,
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  last_login_at TIMESTAMP,
  profile_picture_url TEXT
);

-- 角色与权限表 (RBAC)
CREATE TABLE roles (
  role_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  role_name VARCHAR(50) UNIQUE NOT NULL,   -- 'ROLE_USER' | 'ROLE_CREATOR' | 'ROLE_REVIEWER' | 'ROLE_ADMIN'
  description VARCHAR(255)
);

CREATE TABLE permissions (
  permission_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  permission_name VARCHAR(100) UNIQUE NOT NULL,  -- 'pose:create' | 'pose:review' | 'market:manage'
  resource VARCHAR(50) NOT NULL,
  action VARCHAR(50) NOT NULL
);

CREATE TABLE user_roles (
  user_id UUID REFERENCES users(user_id),
  role_id UUID REFERENCES roles(role_id),
  PRIMARY KEY (user_id, role_id)
);

CREATE TABLE role_permissions (
  role_id UUID REFERENCES roles(role_id),
  permission_id UUID REFERENCES permissions(permission_id),
  PRIMARY KEY (role_id, permission_id)
);

-- 创作者申请表
CREATE TABLE creator_applications (
  application_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID REFERENCES users(user_id),
  qualification_type VARCHAR(50),          -- 'certification' | 'experience' | 'other'
  qualification_documents TEXT[],           -- 资质文件URL数组
  bio TEXT,
  status VARCHAR(20) DEFAULT 'pending',    -- 'pending' | 'approved' | 'rejected'
  reviewer_id UUID REFERENCES users(user_id),
  review_comment TEXT,
  submitted_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  reviewed_at TIMESTAMP,
  updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- 刷新令牌表
CREATE TABLE refresh_tokens (
  token_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID REFERENCES users(user_id),
  token_hash VARCHAR(255) UNIQUE NOT NULL,
  expires_at TIMESTAMP NOT NULL,
  revoked BOOLEAN DEFAULT FALSE,
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  device_id VARCHAR(255)
);
```

**核心API端点**：

| 端点 | 方法 | 描述 | 认证 |
|------|------|------|------|
| `/auth/register` | POST | 用户注册 | 公开 |
| `/auth/login` | POST | 用户登录 (返回JWT + RefreshToken) | 公开 |
| `/auth/refresh` | POST | 刷新JWT Token | RefreshToken |
| `/auth/logout` | POST | 退出登录 | JWT |
| `/auth/verify-email` | POST | 验证邮箱 | 公开 |
| `/users/me` | GET | 获取当前用户信息 | JWT |
| `/users/me` | PUT | 更新用户信息 | JWT |
| `/users/me/password` | PUT | 修改密码 | JWT |
| `/users/me/creator-apply` | POST | 申请成为创作者 | JWT |
| `/admin/users` | GET | 用户列表 (管理后台) | JWT + ADMIN |
| `/admin/users/{id}/suspend` | POST | 暂停用户 | JWT + ADMIN |

### 2.3 姿势库服务 (Pose Service)

| 属性 | 设计决策 |
|------|----------|
| **技术选型** | Spring Boot 3.x + Spring Data JPA + Hibernate |
| **核心职责** | 姿势CRUD、版本管理、搜索、离线包生成、资产文件管理 |
| **数据存储** | PostgreSQL (姿势主数据、版本、标签、分类) |
| **搜索索引** | Elasticsearch (全文搜索、过滤、排序) |
| **对象存储** | MinIO / S3 (模型文件、图片、视频、音频) |
| **缓存策略** | Redis缓存热门姿势详情 (TTL 1h) |

**核心数据模型**：

```sql
-- 姿势主表
CREATE TABLE poses (
  pose_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  name VARCHAR(255) NOT NULL,
  name_localized JSONB,                    -- 多语言名称 {'zh': '下犬式', 'en': 'Downward Dog'}
  description TEXT,
  description_localized JSONB,              -- 多语言描述
  type VARCHAR(50) NOT NULL,               -- 'yoga' | 'fitness' | 'rehabilitation' | 'dance'
  category VARCHAR(50),                    -- 'standing' | 'sitting' | 'lying' | 'balance' | 'inversion'
  difficulty INTEGER NOT NULL CHECK (difficulty BETWEEN 1 AND 5),
  duration_seconds INTEGER DEFAULT 30,
  target_muscles TEXT[],                   -- 目标肌群数组
  tags TEXT[],                             -- 标签数组
  benefits TEXT[],                         -- 益处描述
  status VARCHAR(20) DEFAULT 'draft',      -- 'draft' | 'reviewing' | 'published' | 'unpublished'
  version VARCHAR(20) DEFAULT '1.0.0',
  is_marketplace BOOLEAN DEFAULT FALSE,
  creator_id UUID REFERENCES users(user_id),
  reviewer_id UUID REFERENCES users(user_id),
  review_comment TEXT,
  view_count INTEGER DEFAULT 0,
  like_count INTEGER DEFAULT 0,
  usage_count INTEGER DEFAULT 0,
  created_by UUID REFERENCES users(user_id),
  updated_by UUID REFERENCES users(user_id),
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  published_at TIMESTAMP,
  unpublished_at TIMESTAMP,
  unpublished_reason TEXT
);

-- 姿势版本历史表
CREATE TABLE pose_versions (
  version_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  pose_id UUID REFERENCES poses(pose_id),
  version VARCHAR(20) NOT NULL,
  changelog TEXT,
  keypoint_data JSONB NOT NULL,            -- 17关键点标准数据
  angle_constraints JSONB,                 -- 角度约束
  tolerance JSONB,                         -- 容差配置
  model_file_url TEXT NOT NULL,
  model_file_size INTEGER,
  model_checksum VARCHAR(255),
  min_app_version VARCHAR(20),
  created_by UUID REFERENCES users(user_id),
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  is_active BOOLEAN DEFAULT FALSE
);

-- 姿势资产表
CREATE TABLE pose_assets (
  asset_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  pose_id UUID REFERENCES poses(pose_id),
  asset_type VARCHAR(50) NOT NULL,         -- 'thumbnail' | 'preview_image' | 'guide_video' | 'audio_guide'
  language VARCHAR(10),                    -- 语言代码 (音频多语言)
  file_url TEXT NOT NULL,
  file_size INTEGER,
  mime_type VARCHAR(100),
  width INTEGER,                           -- 图片/视频宽度
  height INTEGER,                          -- 图片/视频高度
  duration_seconds INTEGER,                -- 视频/音频时长
  sort_order INTEGER DEFAULT 0,
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- 姿势标签表
CREATE TABLE pose_tags (
  tag_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  tag_name VARCHAR(100) UNIQUE NOT NULL,
  tag_name_localized JSONB,
  category VARCHAR(50),                   -- 'body_part' | 'benefit' | 'level' | 'style'
  usage_count INTEGER DEFAULT 0
);

-- 姿势-标签关联
CREATE TABLE pose_tag_relations (
  pose_id UUID REFERENCES poses(pose_id),
  tag_id UUID REFERENCES pose_tags(tag_id),
  PRIMARY KEY (pose_id, tag_id)
);
```

**核心API端点**：

| 端点 | 方法 | 描述 | 认证 | 关联用户故事 |
|------|------|------|------|-------------|
| `/poses` | GET | 查询姿势列表 (分页+过滤) | 可选 | US-PSM Section 3.1 |
| `/poses/search` | GET | 全文搜索姿势 | 可选 | US-PSM Section 3.1 |
| `/poses/{id}` | GET | 获取姿势详情 | 可选 | US-PSM Section 3.1 |
| `/poses` | POST | 创建姿势 (草稿) | JWT + CREATOR | US-PSM Section 3.1 |
| `/poses/{id}` | PUT | 更新姿势 | JWT + CREATOR | US-PSM Section 3.1 |
| `/poses/{id}/submit` | POST | 提交审核 | JWT + CREATOR | US-PSM Section 5.1 |
| `/poses/{id}/review` | POST | 审核姿势 | JWT + REVIEWER | US-PSM Section 5.1 |
| `/poses/{id}/publish` | POST | 发布姿势 | JWT + ADMIN | US-PSM Section 5.1 |
| `/poses/{id}/unpublish` | POST | 下架姿势 | JWT + ADMIN | US-PSM Section 5.1 |
| `/poses/{id}/versions` | GET | 获取版本历史 | JWT + CREATOR | US-PSM Section 4.1 |
| `/poses/{id}/versions/{version}/rollback` | POST | 回滚到指定版本 | JWT + ADMIN | US-PSM Section 4.1 |
| `/poses/{id}/offline-pack` | GET | 生成离线包下载URL | JWT | US-OFF Section 3.1 |
| `/poses/tags` | GET | 获取标签列表 | 公开 | — |

### 2.4 市场交易服务 (Market Service)

| 属性 | 设计决策 |
|------|----------|
| **技术选型** | Spring Boot 3.x + Spring Data JPA + 分布式事务 (Saga模式) |
| **核心职责** | 姿势上架/下架、订单管理、支付回调处理、退款、提现管理 |
| **数据存储** | PostgreSQL (订单表、提现表、结算表) |
| **支付网关** | Stripe / PayPal 聚合支付 |
| **事务管理** | Saga模式：订单创建 → 支付 → 姿势解锁 → 创作者收入入账 |
| **缓存策略** | Redis缓存热门姿势价格 (TTL 10min) |

**核心数据模型**：

```sql
-- 市场姿势扩展 (关联poses表)
CREATE TABLE market_poses (
  pose_id UUID PRIMARY KEY REFERENCES poses(pose_id),
  price DECIMAL(10, 2) DEFAULT 0,
  currency VARCHAR(3) DEFAULT 'USD',
  platform_fee_percentage INTEGER DEFAULT 30,  -- 平台分成百分比
  is_free BOOLEAN DEFAULT FALSE,
  preview_pose_ids UUID[],                      -- 试看姿势ID列表
  preview_video_url TEXT,                       -- 预览视频URL
  preview_duration_seconds INTEGER,
  sales_count INTEGER DEFAULT 0,
  total_revenue DECIMAL(15, 2) DEFAULT 0,
  average_rating DECIMAL(3, 2) DEFAULT 0,
  total_reviews INTEGER DEFAULT 0,
  rating_distribution JSONB DEFAULT '{"5":0,"4":0,"3":0,"2":0,"1":0}',
  conversion_rate DECIMAL(5, 2) DEFAULT 0,      -- 浏览→购买转化率 %
  market_status VARCHAR(20) DEFAULT 'draft',    -- 'draft' | 'pending_review' | 'published' | 'unpublished'
  submitted_for_review_at TIMESTAMP,
  reviewed_at TIMESTAMP,
  review_comment TEXT,
  published_at TIMESTAMP,
  unpublished_at TIMESTAMP,
  unpublished_reason TEXT,
  updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- 订单表
CREATE TABLE orders (
  order_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  order_number VARCHAR(50) UNIQUE NOT NULL,    -- 可读订单号: ORD-20260821-001
  buyer_id UUID REFERENCES users(user_id),
  pose_id UUID REFERENCES poses(pose_id),
  price DECIMAL(10, 2) NOT NULL,
  currency VARCHAR(3) DEFAULT 'USD',
  platform_fee DECIMAL(10, 2) NOT NULL,
  creator_earnings DECIMAL(10, 2) NOT NULL,
  payment_method VARCHAR(50) NOT NULL,         -- 'apple_pay' | 'google_pay' | 'credit_card' | 'paypal'
  payment_status VARCHAR(20) DEFAULT 'pending', -- 'pending' | 'completed' | 'failed' | 'refunded'
  payment_transaction_id VARCHAR(255),
  payment_completed_at TIMESTAMP,
  order_status VARCHAR(20) DEFAULT 'pending',   -- 'pending' | 'completed' | 'refunded' | 'dispute'
  refund_status VARCHAR(20),                    -- 'none' | 'requested' | 'approved' | 'rejected' | 'processed'
  refund_reason TEXT,
  refund_requested_at TIMESTAMP,
  refund_approved_at TIMESTAMP,
  refund_processed_at TIMESTAMP,
  refund_transaction_id VARCHAR(255),
  buyer_ip VARCHAR(45),
  user_agent TEXT,
  expires_at TIMESTAMP,                         -- 7天退款窗口
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- 创作者收入账本
CREATE TABLE creator_ledger (
  ledger_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  creator_id UUID REFERENCES users(user_id),
  order_id UUID REFERENCES orders(order_id),
  amount DECIMAL(10, 2) NOT NULL,
  currency VARCHAR(3) DEFAULT 'USD',
  transaction_type VARCHAR(20) NOT NULL,        -- 'sale' | 'refund' | 'adjustment'
  balance_before DECIMAL(10, 2) NOT NULL,
  balance_after DECIMAL(10, 2) NOT NULL,
  description TEXT,
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- 提现申请
CREATE TABLE withdrawals (
  withdrawal_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  creator_id UUID REFERENCES users(user_id),
  amount DECIMAL(10, 2) NOT NULL,
  currency VARCHAR(3) DEFAULT 'USD',
  fee DECIMAL(10, 2) DEFAULT 0,
  net_amount DECIMAL(10, 2) NOT NULL,
  payment_method VARCHAR(50) NOT NULL,          -- 'paypal' | 'bank_transfer'
  account_info JSONB NOT NULL,                  -- 加密存储账户信息
  status VARCHAR(20) DEFAULT 'pending',         -- 'pending' | 'approved' | 'processing' | 'completed' | 'failed'
  requested_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  approved_at TIMESTAMP,
  processed_at TIMESTAMP,
  completed_at TIMESTAMP,
  failure_reason TEXT,
  transaction_id VARCHAR(255),
  notes TEXT
);

-- 评价表
CREATE TABLE reviews (
  review_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  pose_id UUID REFERENCES poses(pose_id),
  order_id UUID REFERENCES orders(order_id),
  user_id UUID REFERENCES users(user_id),
  rating INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 5),
  comment TEXT,
  is_verified_purchase BOOLEAN DEFAULT TRUE,
  likes INTEGER DEFAULT 0,
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  is_deleted BOOLEAN DEFAULT FALSE,
  UNIQUE (order_id)  -- 一个订单只能评价一次
);

-- 举报表
CREATE TABLE reports (
  report_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  reporter_id UUID REFERENCES users(user_id),
  target_type VARCHAR(20) NOT NULL,             -- 'pose' | 'creator' | 'review'
  target_id UUID NOT NULL,
  report_type VARCHAR(30) NOT NULL,             -- 'copyright_infringement' | 'inappropriate_content' | 'false_advertising' | 'spam' | 'other'
  description TEXT,
  evidence_urls TEXT[],
  status VARCHAR(20) DEFAULT 'pending',         -- 'pending' | 'under_review' | 'resolved' | 'dismissed'
  handler_id UUID REFERENCES users(user_id),
  handler_notes TEXT,
  resolution TEXT,
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
  resolved_at TIMESTAMP
);
```

**核心API端点**：

| 端点 | 方法 | 描述 | 认证 |
|------|------|------|------|
| `/market/poses` | GET | 市场首页 (推荐/热门/最新) | 可选 |
| `/market/poses/{id}` | GET | 获取市场姿势详情 | 可选 |
| `/market/poses/{id}/purchase` | POST | 购买姿势包 (创建订单) | JWT |
| `/market/orders` | GET | 获取用户订单列表 | JWT |
| `/market/orders/{id}` | GET | 获取订单详情 | JWT |
| `/market/orders/{id}/refund` | POST | 申请退款 | JWT |
| `/market/poses/{id}/reviews` | POST | 提交评价 | JWT (已购) |
| `/market/poses/{id}/reviews` | GET | 获取评价列表 | 公开 |
| `/market/creator/dashboard` | GET | 创作者数据看板 | JWT + CREATOR |
| `/market/creator/withdrawals` | POST | 申请提现 | JWT + CREATOR |
| `/market/creator/withdrawals` | GET | 获取提现历史 | JWT + CREATOR |
| `/market/creator/ledger` | GET | 获取收入明细 | JWT + CREATOR |
| `/market/reports` | POST | 提交举报 | JWT |
| `/admin/market/reports` | GET | 举报列表 (管理员) | JWT + ADMIN |
| `/admin/market/withdrawals` | GET | 提现申请列表 (管理员) | JWT + ADMIN |

**支付回调处理流程**：

```
[支付网关回调]
    ↓
[验证签名 → 校验订单]
    ↓
[更新订单状态为 "completed"]
    ↓
[创建创作者收入记录 (分成后)]
    ↓
[更新市场姿势销售统计]
    ↓
[通知用户服务 → 解锁姿势包]
    ↓
[通知同步服务 → 推送姿势包到用户设备]
    ↓
[触发 Analytics 事件 (销售统计)]
```

### 2.5 数据同步服务 (Sync Service)

| 属性 | 设计决策 |
|------|----------|
| **技术选型** | Spring Boot 3.x + WebSocket (实时同步) + 批处理同步 |
| **核心职责** | 训练记录同步、冲突检测与解决、跨设备协调 |
| **数据存储** | PostgreSQL (同步记录、冲突记录) |
| **同步协议** | 增量同步 (基于时间戳和版本号) |
| **冲突解决** | 自动策略 (Last Write Wins / 完整数据优先) + 手动解决 |

**核心数据模型**：

```sql
-- 同步记录表
CREATE TABLE sync_records (
  sync_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID REFERENCES users(user_id),
  device_id VARCHAR(255) NOT NULL,
  record_type VARCHAR(50) NOT NULL,            -- 'training_record' | 'user_profile' | 'preference'
  record_payload JSONB NOT NULL,               -- 完整记录数据
  record_version VARCHAR(20),                  -- 数据版本
  operation_type VARCHAR(20) NOT NULL,         -- 'create' | 'update' | 'delete'
  sync_status VARCHAR(20) DEFAULT 'pending',   -- 'pending' | 'synced' | 'conflict'
  synced_at TIMESTAMP,
  conflict_id UUID,
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- 冲突记录表
CREATE TABLE sync_conflicts (
  conflict_id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id UUID REFERENCES users(user_id),
  device_id_a VARCHAR(255) NOT NULL,
  device_id_b VARCHAR(255) NOT NULL,
  record_id_a VARCHAR(255) NOT NULL,
  record_id_b VARCHAR(255) NOT NULL,
  conflict_type VARCHAR(30) NOT NULL,          -- 'timestamp' | 'data_field' | 'version'
  conflict_details JSONB NOT NULL,
  resolution_strategy VARCHAR(20) DEFAULT 'pending', -- 'pending' | 'manual' | 'auto_latest' | 'auto_complete'
  resolved_by UUID REFERENCES users(user_id),
  resolved_value JSONB,
  resolved_at TIMESTAMP,
  created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);
```

**核心API端点**：

| 端点 | 方法 | 描述 | 认证 |
|------|------|------|------|
| `/sync/upload` | POST | 批量上传训练记录 | JWT |
| `/sync/download` | GET | 下载增量更新 (自上次同步后) | JWT |
| `/sync/status` | GET | 获取同步状态 | JWT |
| `/sync/conflicts` | GET | 获取冲突列表 | JWT |
| `/sync/conflicts/{id}/resolve` | POST | 解决冲突 | JWT |
| `/sync/websocket` | WS | WebSocket实时同步 | JWT |

### 2.6 分析洞察服务 (Analytics Service)

| 属性 | 设计决策 |
|------|----------|
| **技术选型** | Spring Boot 3.x + ClickHouse (时序数据分析) |
| **核心职责** | 用户训练分析、姿势热门排行、创作者报表、平台运营看板 |
| **数据存储** | ClickHouse / TimescaleDB (时序数据) |
| **数据管道** | 通过Kafka从其他服务异步接收事件 |

**核心数据模型** (ClickHouse):

```sql
-- 训练事件表
CREATE TABLE training_events (
  event_id UUID,
  user_id UUID,
  pose_id UUID,
  session_id UUID,
  match_score UInt8,
  duration_seconds UInt16,
  event_type String,             -- 'start' | 'progress' | 'complete' | 'abandon'
  device_type String,
  app_version String,
  network_type String,
  event_time DateTime,
  ingestion_time DateTime DEFAULT now()
) ENGINE = MergeTree()
PARTITION BY toYYYYMM(event_time)
ORDER BY (user_id, event_time);

-- 姿势每日统计表 (物化视图)
CREATE MATERIALIZED VIEW pose_daily_stats
ENGINE = SummingMergeTree()
ORDER BY (pose_id, stat_date)
AS SELECT
  pose_id,
  toDate(event_time) AS stat_date,
  COUNT(*) AS total_attempts,
  COUNTIf(event_type = 'complete') AS completions,
  AVG(match_score) AS avg_match_score,
  sum(duration_seconds) AS total_duration_seconds
FROM training_events
WHERE event_type IN ('complete', 'abandon')
GROUP BY pose_id, stat_date;
```

## 3. 服务间通信与事件驱动

### 3.1 同步通信 (REST)

| 调用场景 | 调用方 | 被调用方 | 超时配置 |
|----------|--------|----------|----------|
| 用户认证验证 | API Gateway | Auth Service | 2s |
| 订单支付后解锁姿势 | Market Service | Pose Service | 5s |
| 同步时获取用户信息 | Sync Service | User Service | 3s |

### 3.2 异步通信 (Kafka/RabbitMQ)

| 事件类型 | 生产者 | 消费者 | 用途 |
|----------|--------|--------|------|
| `user.registered` | Auth Service | Analytics, Notification | 欢迎邮件、分析初始化 |
| `pose.published` | Pose Service | Market, Notification | 上架市场、通知创作者 |
| `order.completed` | Market Service | Sync, Analytics, Notification | 解锁姿势、统计、订单确认 |
| `training.completed` | Sync Service | Analytics | 训练数据分析 |
| `withdrawal.requested` | Market Service | Admin (邮件) | 提现审批通知 |
| `report.submitted` | Market Service | Admin (邮件) | 举报通知 |

---

## 4. 可观测性设计

### 4.1 日志规范

| 日志级别 | 输出内容 | 输出目标 |
|----------|----------|----------|
| **ERROR** | 系统错误、异常堆栈 | ELK + 告警 |
| **WARN** | 业务警告 (重试、降级) | ELK |
| **INFO** | 关键业务事件 | ELK + 控制台 |
| **DEBUG** | 详细调试信息 | 控制台 (仅开发) |

### 4.2 指标采集

| 指标类型 | 采集内容 | 告警阈值 |
|----------|----------|----------|
| **请求指标** | QPS、延迟分布 (P50/P95/P99)、错误率 | P99 > 1s, 错误率 > 5% |
| **业务指标** | 订单量、用户注册量、姿势发布量 | 异常下降 > 50% |
| **资源指标** | CPU、内存、连接数、GC 频率 | CPU > 80%, 内存 > 85% |

### 4.3 分布式追踪

| 组件 | 技术方案 | 采样率 |
|------|----------|--------|
| 追踪系统 | Jaeger / Zipkin | 10% (高负载时降至 1%) |
| 传播格式 | W3C Trace Context | — |

---

## 5. 部署与扩展策略

| 服务 | 实例数 (Min) | 实例数 (Max) | CPU Request | Memory Request |
|------|--------------|--------------|-------------|----------------|
| API Gateway | 2 | 6 | 500m | 512Mi |
| Auth Service | 2 | 4 | 250m | 512Mi |
| User Service | 2 | 4 | 250m | 512Mi |
| Pose Service | 2 | 8 | 500m | 1Gi |
| Market Service | 2 | 6 | 500m | 1Gi |
| Sync Service | 2 | 4 | 250m | 512Mi |
| Analytics Service | 1 | 2 | 500m | 1Gi |
| Notification Service | 1 | 3 | 250m | 256Mi |

---

## 6. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 云端后端微服务的核心架构设计文档，部署配置请参考 [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) Section 3.1（K8s资源限制）和 Section 4.2（各微服务资源配置），JVM调优请参考 [Memory-And-GC-Tuning](../04-OPER/Memory-And-GC-Tuning.md) Section 3.1（JVM堆内存配置），API契约请参考 [Edge-Cloud-Protocol-Specs](./Edge-Cloud-Protocol-Specs.md) Section 5.1（API端点设计），性能目标请参考 [Cloud-API-P99-Latency-SLA](../06-NONF/Cloud-API-P99-Latency-SLA.md) Section 3.1（各API延迟目标），安全设计请参考 [OAuth2-JWT-Authentication-RBAC](../05-QUAL/OAuth2-JWT-Authentication-RBAC.md) Section 3.1（角色权限矩阵）和 Section 4.1（JWT认证流程），容灾设计请参考 [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) Section 3.1（多AZ部署）和 Section 4.2（故障恢复时间目标）。*