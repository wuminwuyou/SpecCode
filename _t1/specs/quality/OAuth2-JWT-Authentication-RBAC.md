# SmartPose - 质量与安全：OAuth2 认证与 JWT 授权

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 2.4 (标准错误码体系), Section 3 (认证协议)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2.1 (API Gateway 认证策略), Section 2.2 (认证与用户服务)
- [User-Story-Pose-Management](../01-PROD/User-Story-Pose-Management.md) — Section 2.1 (角色定义), Section 2.2 (权限矩阵)
- [Java-Spring-Backend-Style](../03-ENGR/Java-Spring-Backend-Style.md) — Section 4.1 (@PreAuthorize 权限控制)
- [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) — Section 3 (日志格式规范), Section 6 (敏感信息脱敏)
- [Data-Encryption-And-Masking](../05-QUAL/Data-Encryption-And-Masking.md) — Section 5 (密钥存储与管理)
- [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) — Section 3.1 (多AZ部署), Section 4.2 (故障恢复时间目标)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端**身份认证（Authentication）与授权（Authorization）**体系规范，覆盖：

- OAuth2 授权码 + PKCE 流程、JWT 令牌的签发/验证/刷新/登出
- 基于角色的访问控制（RBAC）模型：角色、权限、资源矩阵
- API Gateway 统一的鉴权与白名单路由策略
- Token 全生命周期管理（轮换、重用检测、吊销、多设备会话）
- 安全控制（密钥管理、防重放、CSRF/XSS、审计日志）与跨批次联动

### 1.2 设计目标与威胁模型

| 安全目标 / 威胁 | 缓解措施 | 章节 |
|------------------|----------|------|
| 认证完整性 / Token 窃取 | TLS 1.2+、证书固定、Bearer 头、Refresh 仅存 Keychain/Keystore | §2.2, §6.3 |
| 授权最小化 / 越权访问 | 默认拒绝 + 角色×权限矩阵 + 网关/服务双层校验 | §3, §7 |
| 令牌可吊销 / Refresh 复用 | jti 黑名单 + refresh 轮换 + 重用检测 | §5 |
| 可审计 | 关键事件全量记录，PII 脱敏 | §6.5 |
| 重放攻击 | jti 唯一 + 5 分钟时间窗 + 一次性消费 | §6.2 |
| CSRF / XSS / 会话固定 | SameSite + 无 Cookie 会话 + 登录重建会话 + CSP | §6.3 |
| 密钥泄露 | 私钥不出内存 + 定期轮换 + KMS/HSM 托管 | §4.1.4, §8.1 |

---

## 2. 认证架构

### 2.1 OAuth2 流程选型

| 客户端类型 | 授权流程 | 说明 | 使用场景 |
|------------|----------|------|----------|
| **移动端 App** | 授权码 + PKCE | `code_challenge` 采用 S256，杜绝授权码截获换取 Token | iOS / Android |
| **内部服务** | 客户端凭据 | 服务间调用使用 `client_id` + `client_secret` | Gateway → 各微服务 |
| **第三方/电视端（可选）** | 设备码流 | 用户在其他设备完成授权，受限设备展示码输入 | 智能电视等无键盘设备 |

### 2.2 授权码 + PKCE 完整流程（主流程）

```
[移动端 App]              [API Gateway]            [Auth Service]           [DB/Redis]
    │ 1. 生成 code_verifier → code_challenge=S256(code_verifier)
    │ 2. GET /oauth/authorize?client_id&code_challenge&state&redirect_uri ─►
    │                        3. 校验登录态 → 返回授权页/302
    │◄────────────────────────────────────────────────────────────────────
    │ 4. 用户登录 + 授权（如已登录则跳过）
    │ 5. POST /oauth/token { code, code_verifier, redirect_uri, client_id } ─►
    │                            6. 校验 code + PKCE；签发 access(RS256,1h)
    │                              + refresh(opaque,30d)；写 refresh_tokens + Redis session
    │◄────────────────────────────────────────────────────────────────────
    │ 7. 返回 { access_token, refresh_token, expires_in, token_type }
    │ 8. 后续请求带 Bearer <access_token>，过期前 5 分钟自动 /auth/refresh 轮换
```

> **state 参数**：授权请求必须携带 `state`（随机值），回调时校验防 CSRF 授权码注入；`redirect_uri` 必须与注册的精确匹配，禁止通配。

### 2.3 令牌类型

| 令牌 | 格式 | 有效期 | 存储位置 | 传输方式 |
|------|------|--------|----------|----------|
| **access_token** | JWT (RS256) | 1 小时 | 移动端内存（不落盘） | `Authorization: Bearer` |
| **refresh_token** | 不透明随机串（哈希入库） | 30 天 | Keychain / Keystore | 仅 POST body，永不进 URL |
| **authorization_code** | 一次性随机串 | 5 分钟 | Auth 服务内存 | 仅授权回调流程 |
| **device_code**（可选） | 不透明随机串 | 15 分钟（轮询间隔 5s） | 第三方设备 | 设备码流专用 |

### 2.4 网关角色

| 职责 | 说明 |
|------|------|
| **统一入口鉴权** | 所有非白名单请求先校验 JWT（签名 + 过期 + iss/aud + jti 去重） |
| **身份透传** | 校验通过后把 `sub`/`roles`/`permissions` 注入 `X-User-ID` / `X-User-Roles` 头，下游信任网关 |
| **集中吊销** | 校验 `jti` 是否命中 Redis 吊销列表（黑名单），命中即 2001 |
| **限流与审计** | 登录/刷新端点独立限流；认证事件输出审计日志（见 Section 6.5） |

---

## 3. 角色权限模型

### 3.1 角色权限矩阵

**角色定义**（对齐 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.2 与 [User-Story-Pose-Management](../01-PROD/User-Story-Pose-Management.md) Section 2.1）：

| 角色 | 角色码 | 典型人群 | 核心职责 |
|------|--------|----------|----------|
| 普通用户 | `ROLE_USER` | 注册用户（默认） | 浏览/训练/购买 |
| 创作者 | `ROLE_CREATOR` | 审核通过的内容创作者 | 创建/提交/上架姿势 |
| 审核员 | `ROLE_REVIEWER` | 内容质量团队 | 审核姿势与市场内容 |
| 管理员 | `ROLE_ADMIN` | 平台运营/系统 | 用户管理、发布下架、配置 |

**权限命名规范**：`{resource}:{action}`，全小写冒号分隔；`admin:*` 为管理员通配。前缀约定：`pose:*` 姿势库（`pose:create/edit/review/publish`）、`market:*` 市场（`market:manage/refund/moderate`）、`user:*` 用户（`user:read/suspend/role_assign`）、`admin:*` 平台管理（`admin:config/audit`）。

**角色 × 权限完整矩阵**：

| 权限 | ROLE_USER | ROLE_CREATOR | ROLE_REVIEWER | ROLE_ADMIN |
|----------------------|:---------:|:------------:|:-------------:|:----------:|
| `pose:read` | ✅ | ✅ | ✅ | ✅ |
| `pose:create` | ❌ | ✅ | ❌ | ✅ |
| `pose:edit`（仅自己的草稿） | ❌ | ✅ | ❌ | ✅ |
| `pose:review` | ❌ | ❌ | ✅ | ✅ |
| `pose:publish` | ❌ | ❌ | ❌ | ✅ |
| `pose:unpublish` | ❌ | ❌ | ❌ | ✅ |
| `market:buy` | ✅ | ✅ | ✅ | ✅ |
| `market:manage` | ❌ | ✅（仅自己的） | ❌ | ✅ |
| `market:moderate` | ❌ | ❌ | ✅ | ✅ |
| `user:suspend` | ❌ | ❌ | ❌ | ✅ |
| `user:role_assign` | ❌ | ❌ | ❌ | ✅ |
| `admin:*` | ❌ | ❌ | ❌ | ✅ |

**默认权限分配**（注册即得）：

| 步骤 | 分配内容 | 触发 |
|------|----------|------|
| 注册成功 | `ROLE_USER` + `pose:read` + `market:buy` | 邮箱验证通过后 |
| 创作者申请通过 | 追加 `ROLE_CREATOR` + `pose:create/edit` + `market:manage` | 审批通过事件 |
| 审核员入职 | 追加 `ROLE_REVIEWER` + `pose:review` + `market:moderate` | 管理员后台授权 |
| 管理员 | `ROLE_ADMIN` + `admin:*` | 系统初始化/安全审批 |

**创作者申请 → 审批流程**（对齐 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.2 `creator_applications` 表）：

```
[ROLE_USER] 提交申请（资质+bio）→ [Auth Service] 写入 creator_applications (pending)
    ↓
[ROLE_REVIEWER] 审核：通过 → 追加 ROLE_CREATOR（即时写入 user_roles/role_permissions）
                 驳回 → 保留 ROLE_USER，冷却 30 天可重申
    ↓
[角色变更事件] → 审计日志 + 通知服务推送
```

### 3.2 权限变更治理

| 治理项 | 规范 |
|--------|------|
| **变更流程** | 角色/权限变更仅允许管理员通过管理后台发起，禁止直连数据库改表 |
| **审批要求** | 新增权限点、管理员角色授予需安全负责人审批，记录工单号 |
| **生效方式** | JWT 内嵌角色快照（最长 1h 生效）+ 网关黑名单即时拦截高风险吊销 |
| **变更审计** | 每次变更输出 `AUDIT` 审计日志（操作人、目标、权限变更前后、原因） |

---

## 4. JWT 认证机制

### 4.1 JWT认证流程

**签发 / 验证 / 刷新 / 登出 时序**：

```
[客户端]              [API Gateway]                [Auth Service]
    │ 登录（OAuth2 授权码）                               │ 签发 access+refresh
    │◄──────────────────────────────────────────────────│
    │ 1. GET /api/v1/poses  Authorization: Bearer       │
    │──────────────────────────────────────────────────►│
    │  2. 验签 + 校验 iss/aud/exp/nbf/jti(Redis) + 注入角色头 → 转发下游
    │  3. 通过 → 200；失败 → 401/2001
    │◄──────────────────────────────────────────────────│
    │ 4. 过期前 5min → POST /auth/refresh                │ 校验哈希/有效期 → 轮换
    │◄──────────────────────────────────────────────────│ 返回新令牌对
    │ 5. 登出 → 吊销 refresh + jti 入黑名单              │
    │──────────────────────────────────────────────────►│
```

**JWT Payload 结构示例**：

```json
{
  "sub": "user_123456",
  "email": "user@example.com",
  "roles": ["ROLE_USER", "ROLE_CREATOR"],
  "permissions": ["pose:read", "pose:create", "pose:edit", "market:buy"],
  "iat": 1724256000,
  "nbf": 1724256000,
  "exp": 1724259600,
  "iss": "smartpose-auth",
  "aud": "smartpose-api",
  "jti": "jwt_abc123",
  "device_id": "device_abc123",
  "session_id": "sess_0001"
}
```

| 字段 | 必填 | 说明 |
|------|:----:|------|
| `sub` | ✅ | 用户 UUID，全系统身份主键 |
| `iss` / `aud` | ✅ | 固定 `smartpose-auth` / `smartpose-api`，网关强校验 |
| `exp` / `iat` / `nbf` / `jti` | ✅ | 有效期 1h、防提前使用；`jti` 唯一防重放与吊销 |
| `roles` / `permissions` | ✅ | 网关注入头的来源，服务侧以此做 RBAC |
| `email` / `device_id` / `session_id` | 否 | 业务上下文，不含 PII 之外的敏感字段 |

**密钥管理**（详细存储策略见 [Data-Encryption-And-Masking](../05-QUAL/Data-Encryption-And-Masking.md) Section 5）：

| 项 | 规范 |
|----|------|
| 算法 | RS256（非对称），签名私钥仅 Auth Service 持有 |
| 验证公钥 | 网关与各服务通过 JWKS 端点 `/oauth/.well-known/jwks.json` 定时拉取（缓存 TTL 5min） |
| 私钥存储 | KMS/HSM 托管，私钥明文不进配置文件与日志（[Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) Section 6.3） |
| 轮换 | 双密钥并行：新旧密钥各保留 1 个 `kid`；签发立即切新，验证兼容旧密钥 24h 后弃用 |

### 4.2 API鉴权要求

**网关校验规则**：

| 校验项 | 规则 | 失败返回 |
|--------|------|----------|
| Header 存在性 | 受保护接口必须有 `Authorization: Bearer` | 401 / 2001 |
| 签名 & 算法 | 使用当前/上轮 `kid` 对应公钥验签，拒绝 `none` 与非 RS256 | 401 / 2001 |
| 过期 / 生效时间 | `exp` ≤ now → 过期；`nbf` > now → 无效 | 401 / 2002 |
| iss / aud | 必须等于 `smartpose-auth` / `smartpose-api` | 401 / 2001 |
| jti 吊销 | 命中 Redis 黑名单或 `sub` 被暂停 | 403 / 2005 |
| 角色 / 权限 | 接口所需角色/权限缺失 | 403 / 2004 |

**路由白名单表**（白名单请求不校验 JWT）：

| 路径 | 方法 | 说明 | 限流 |
|------|------|------|------|
| `/api/v1/auth/login` | POST | 登录（授权码换取） | 20 req/min |
| `/api/v1/auth/register` | POST | 注册 | 10 req/min/IP |
| `/api/v1/auth/verify-email` | POST | 邮箱验证 | 20 req/min |
| `/api/v1/oauth/.well-known/jwks.json` | GET | JWKS 公钥 | 公开 |
| `/api/v1/poses` | GET | 公开姿势列表（仅 published） | 200 req/min |
| `/api/v1/market/poses` | GET | 市场首页（仅 published） | 100 req/min |

> 除白名单外，**所有路由默认 JWT Required**。开发期健康检查 `/actuator/health` 另开白名单，不承载业务数据。

**401 / 403 错误语义**（对齐 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 2.4）：

| HTTP | 错误码 | error_type | 场景 | 客户端处理 |
|:----:|--------|------------|------|------------|
| 401 | 2001 | `invalid_token` | 签名错 / 缺 Token / iss/aud 错 | 清除本地令牌，重新登录 |
| 401 | 2002 | `token_expired` | access 已过期 | 用 refresh 静默轮换后重试原请求 |
| 401 | 2003 | `refresh_token_expired` | refresh 过期 / 轮换失败 | 强制重新登录 |
| 403 | 2004 | `insufficient_permission` | 角色/权限不足 | 提示无权限，不重试 |
| 403 | 2005 | `account_suspended` | 账户被暂停 | 全设备登出，联系客服 |

**Token 恢复策略**（弱网/竞态下的幂等重试）：

| 场景 | 策略 |
|------|------|
| 并发刷新 | 同 `session_id` 的刷新请求加锁，重复的 `refresh_token` 复用返回同一新令牌对 |
| 刷新失败（网络） | 指数退避重试（1s → 2s → 4s），最多 3 次，超限走重新登录 |
| 请求队列重放 | 旧 access 失效后，排队请求统一带最新 access 重放一次（仅幂等接口） |
| 离线降级 | 网络不可达时切本地离线包与本地训练，不触发认证（见离线规范） |

---

## 5. Token 生命周期管理

### 5.1 access / refresh 生命周期

| 阶段 | access_token | refresh_token |
|------|--------------|---------------|
| 签发 | OAuth2 授权码换取 | 同一次响应下发 |
| 有效期 | 1 小时 | 30 天 |
| 存储 | 内存（App 进程） | Keychain / Keystore |
| 轮换 | 到期前 5 分钟自动刷新 | **每次刷新必轮换**，旧值立即失效 |
| 吊销 | jti 入 Redis 黑名单（TTL=剩余有效） | 置 `revoked=true` + 删除 Redis session |
| 登出 | 全设备登出 = 吊销全部 session | 同上 |

### 5.2 Refresh 轮换与重用检测

```
[客户端] 发起刷新 → [Auth Service] 查找 token_hash
    ├─ 命中且未吊销 → 签发新令牌对，旧 refresh 标记 rotated
    │     └─ 重用检测：旧 refresh 被再次使用 → 家族疑似泄露
    │        → 吊销该 user 全部 session（force logout）→ AUDIT 告警
    └─ 未命中/已吊销 → 2003 refresh_token_expired
```

| 重用检测信号 | 处置 |
|--------------|------|
| 同一 `refresh_token` 第二次用于轮换 | 视为泄露，吊销整个会话家族 |
| 单 session 短时间刷新频率异常（> 5 次/分钟） | 限流 + 告警，超过阈值吊销 |
| 新旧 Token 交替出现（时钟回退/回放） | 吊销 + 强制重新登录 |

### 5.3 吊销（账户暂停 / 登出）

| 触发场景 | 吊销范围 | 生效时效 |
|----------|----------|----------|
| 用户主动登出（单设备） | 该 `session_id` 的 refresh + jti 入黑名单 | 即时 |
| 全设备登出 | 用户全部 session | 即时 |
| 账户被暂停（2005） | 全部 session + 登录态 | 即时（网关黑名单同步 Redis） |
| 密码修改 / 邮箱变更 | 全部既有 session（安全事件） | 即时 |
| refresh 家族泄露 | 全部 session + 强制改密 | 即时 + 通知 |

### 5.4 多设备会话与设备管理

| 项 | 规范 |
|----|------|
| 会话模型 | 每设备一个 `session_id`，最多 5 个活跃设备会话，超出则自动吊销最旧 |
| 会话标识 | JWT 携带 `device_id` / `session_id`，用于精细化吊销 |
| 新设备登录 | 触发通知（推送/邮件），异常 IP 或未知设备追加安全校验（验证码） |

| 端点 | 方法 | 认证 | 说明 |
|------|------|------|------|
| `/users/me/devices` | GET | JWT | 列出已登录设备 |
| `/users/me/devices/{device_id}` | DELETE | JWT | 吊销指定设备会话 |
| `/auth/logout` | POST | JWT | 登出当前设备 |
| `/auth/logout-all` | POST | JWT | 全设备登出 |

---

## 6. 安全控制

### 6.1 算法与密钥

| 项 | 取值 |
|----|------|
| JWT 签名 | RS256（禁用 `none` / HS 弱密钥），RSA 2048+（KMS 生成），`kid` 区分版本 |
| 轮换周期 | 每季度签发新密钥对；上轮密钥验证期 24h |
| 密码哈希（登录口令） | bcrypt（cost=10），禁止明文/SHA |
| Refresh 存储 | 仅存 SHA-256 哈希，`token_hash` 唯一索引（[Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) §2.2） |
| 密钥载体 | KMS/HSM，私钥明文禁止落盘（[Data-Encryption-And-Masking](../05-QUAL/Data-Encryption-And-Masking.md) §5） |

### 6.2 防重放（jti + 时间窗）

| 控制项 | 规则 |
|--------|------|
| jti 唯一性 | 每次签发生成 UUID，网关对 `(jti, sub)` 做去重 |
| 时间窗 | `nbf` 与 `iat` 相同；允许 ±30s 时钟偏移，超出视为无效 |
| 黑名单窗口 | access 吊销 jti 在 Redis 保留至 `exp` 后 1 分钟，防止边界重放 |
| 授权码一次性 | `authorization_code` 消费后立即删除，重用返回 400 |

### 6.3 CSRF / XSS / 会话固定防护

| 威胁 | 缓解措施 |
|------|----------|
| **CSRF** | 移动端不依赖 Cookie 会话，Bearer 头手动注入；Web 管理后台启用 SameSite=Strict + CSRF Token |
| **XSS** | 管理后台 CSP（禁止 inline 脚本）、转义输出；Token 不写入可被脚本读取的 localStorage |
| **会话固定** | 登录成功即重建会话 ID；JWT 的 `session_id` 由服务端生成 |
| **点击劫持** | 管理后台响应头 `X-Frame-Options: DENY` |

### 6.4 其他强制项

| 项 | 规则 |
|----|------|
| 登录限流 / 弱密码 | 每账户 5 次/15 分钟失败锁定触发验证码；拒绝常见弱口令库命中项 |
| 越权默认拒绝 | 服务端二次校验资源归属（如创作者仅可编辑自己姿势） |
| 过期会话 | 空闲超时 24h 强制重登录 |

### 6.5 审计日志

认证/授权关键事件按 [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) Section 3 输出 `level=INFO`/`WARN` 单行 JSON，`business.type=AUDIT`：

| 审计事件 | 输出内容 | 级别 |
|----------|----------|------|
| 登录成功/失败 | user_id、device_id、IP（脱敏）、来源 | INFO / WARN |
| Token 签发 / 轮换 | user_id、session_id、jti、原因 | INFO |
| 权限不足 | user_id、roles、目标资源、2004 | WARN |
| 账户暂停 | 操作人、目标、原因、2005 | WARN |
| Refresh 重用检测 | session_id、family、触发吊销 | **ERROR**（安全告警） |
| 角色/权限变更 | 操作人、目标、变更前后 | INFO |

> **脱敏红线**：日志严禁输出 JWT 原始值、refresh_token、密码、验证码；邮箱/手机号按 [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) Section 6.2 正则脱敏。

---

## 7. 服务集成

### 7.1 各微服务鉴权表

| 服务 | 端点前缀 | 认证要求 | 角色/权限 | 备注 |
|------|----------|----------|-----------|------|
| **Auth** | `/api/v1/auth/**` | 公开/Refresh | 登录、注册、refresh | refresh 端点为半公开（校验 refresh_token） |
| **User** | `/api/v1/users/**` | JWT | `ROLE_USER`；管理接口 `ROLE_ADMIN` + `user:*` | `/admin/users` 需 ADMIN |
| **Pose** | `/api/v1/poses/**` | JWT（读可放宽） | 读公开；写 `ROLE_CREATOR`/`ROLE_ADMIN`；审核 `ROLE_REVIEWER` | `/admin/**` 需 ADMIN |
| **Market** | `/api/v1/market/**` | JWT | 购买 `ROLE_USER`；创作者 `ROLE_CREATOR`+`market:manage`；审核 `ROLE_REVIEWER` | `/admin/market/**` 需 ADMIN |
| **Sync** | `/api/v1/sync/**` | JWT | `ROLE_USER` | WebSocket 建连携带 JWT |
| **Analytics / Admin** | `/api/v1/analytics/**`、`/api/v1/admin/**` | JWT + 管理员 | `ROLE_ADMIN`（Admin 端点 + `admin:*`） | 平台看板 / 双重校验 |

### 7.2 @PreAuthorize 示例（服务内二次鉴权）

```java
@RestController
@RequestMapping("/api/v1/poses")
public class PoseController {

    // 写：仅创作者/管理员；服务内二次校验资源归属（creator_id == SecurityContext.sub）
    @PostMapping
    @PreAuthorize("hasAnyRole('CREATOR', 'ADMIN')")
    public ResponseEntity<PoseResponse> createPose(@Valid @RequestBody PoseRequest req) { /* ... */ }

    // 审核：仅审核员/管理员
    @PostMapping("/{id}/review")
    @PreAuthorize("hasAnyRole('REVIEWER', 'ADMIN')")
    public ResponseEntity<Void> reviewPose(@PathVariable UUID id, @RequestBody ReviewRequest req) { /* ... */ }

    // 发布/下架：仅管理员
    @PostMapping("/{id}/publish")
    @PreAuthorize("hasRole('ADMIN')")
    public ResponseEntity<Void> publishPose(@PathVariable UUID id) { /* ... */ }
}
```

> 与 [Java-Spring-Backend-Style](../03-ENGR/Java-Spring-Backend-Style.md) Section 4.1 一致：权限注解挂方法级；网关负责认证，服务负责授权与资源归属校验，两层不可互替。

### 7.3 与网关联动

| 协作点 | 说明 |
|--------|------|
| 头注入 | 网关校验后注入 `X-User-ID`、`X-User-Roles`、`X-User-Permissions`；服务禁止信任客户端自带的同名头（网关覆盖/剥离） |
| 错误透传 | 网关统一将 2001-2005 转为 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) §2.4 格式响应 |
| JWKS 刷新 | 网关缓存公钥 5min；轮换期间同时接受新旧 `kid` |
| 限流联动 | 登录 20 req/min、全局限流 10000 req/min（[Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) §2.1） |

---

## 8. 与加密/日志/容灾联动

| 联动主题 | 协作规范 | 关联文档章节 |
|----------|----------|--------------|
| **密钥存储** | JWT 签名私钥与 Refresh 哈希密钥均由 KMS/HSM 托管；静态密钥加密、轮换与备份策略以加密文档为准 | [Data-Encryption-And-Masking](../05-QUAL/Data-Encryption-And-Masking.md) Section 5 |
| **审计日志** | 认证/授权事件按统一 JSON 格式输出，脱敏规则以日志规范为准 | [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) Section 3, 6 |
| **会话容灾** | refresh_tokens 表随 PostgreSQL 主从跨 AZ 复制；AZ 故障 RTO ≤ 15min / RPO ≤ 15min，故障后最近 15 分钟内下发的 refresh 可能丢失，客户端按 2003 强制重新登录即恢复 | [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) Section 3.1, 4.2 |
| **降级保障** | 故障期间登录/认证为最高降级优先级；JWT 验证依赖 Redis（黑名单）不可用时，降级为"仅验签 + 容忍吊销滞后 ≤ 5min"，避免认证单点拖垮主链路 | [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) Section 8 |

**会话恢复验证清单（DR 接管后）**：

```
[dr 接管完成] → ① refresh_tokens 接管成功(RPO 校验) → ② JWKS 公钥一致(跨区同步)
             → ③ Redis 黑名单重建(容忍滞后) → ④ 冒烟：登录→刷新→姿势列表
```

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Architecture Team |

---

*本文档是 SmartPose 质量与安全批次的身份认证与授权核心规范，认证协议与错误码请参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 2.4（标准错误码体系）和 Section 3（认证协议），网关与认证服务设计请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.1（API Gateway）和 Section 2.2（认证与用户服务），角色与权限验收请参考 [User-Story-Pose-Management](../01-PROD/User-Story-Pose-Management.md) Section 2（用户角色与权限），@PreAuthorize 编码规范请参考 [Java-Spring-Backend-Style](../03-ENGR/Java-Spring-Backend-Style.md) Section 4.1（权限控制），审计日志格式请参考 [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) Section 3（日志格式规范）和 Section 6（敏感信息脱敏），密钥存储请参考 [Data-Encryption-And-Masking](../05-QUAL/Data-Encryption-And-Masking.md) Section 5（密钥存储与管理），会话容灾请参考 [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) Section 3.1（多AZ部署）和 Section 4.2（故障恢复时间目标）。*
