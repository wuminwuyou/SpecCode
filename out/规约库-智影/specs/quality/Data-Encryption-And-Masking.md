# SmartPose - 质量与安全：数据加密与脱敏

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Data-Flow-And-State-Topology](../02-ARCH/Data-Flow-And-State-Topology.md) — Section 3.1 (云端数据流), Section 5.3 (敏感字段分布)
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2.2 (users 表 / refresh_tokens), Section 2.4 (withdrawals 表)
- [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) — Section 1.2 (HTTPS 强制与证书固定), Section 6.1 (WebSocket)
- [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) — Section 6 (敏感信息脱敏)
- [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) — Section 9.3 (持久卷与备份)
- [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) — Section 5 (备份与快照)
- [OAuth2-JWT-Authentication-RBAC](./OAuth2-JWT-Authentication-RBAC.md) — Section 4.1 (JWT认证流程)
- [Privacy-OnDevice-Camera-Policy](./Privacy-OnDevice-Camera-Policy.md) — Section 3.1 (本地数据处理原则)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 全链路（端侧 → 传输 → 云端存储 → 日志/显示/导出）的数据加密与脱敏标准，覆盖：

- 数据敏感度分级与对应的加密/脱敏要求
- 传输加密（TLS、证书固定、mTLS、WebSocket）
- 字段级脱敏算法与日志/显示/导出/API 四类脱敏场景
- 密钥管理与信封加密、密钥轮换
- 静态加密（数据库 / 对象存储 / 备份 / Redis / Kafka）
- 端侧本地存储加密
- 加密配置审计、脱敏回归测试与合规映射

### 1.2 加密与脱敏目标

| 目标 | 说明 | 验收口径 |
|------|------|----------|
| **传输保密性** | 全量 API/WebSocket 走 TLS 1.2+，杜绝明文裸奔 | 无 HTTP 明文端点（监控扫描零命中） |
| **存储保密性** | 高度敏感字段静态加密，含备份与日志落盘 | 数据库/备份卷按加密标准配置 |
| **最小可读** | 未授权方无法还原敏感明文 | 脱敏规则在输出侧强制生效 |
| **不可抵赖** | 密钥使用、脱敏规则变更全程可审计 | 审计日志 100% 留存 |
| **合规可证** | 满足 GDPR / CCPA / 个保法加密与脱敏义务 | 见 Section 8.3 合规映射 |

### 1.3 纵深防御模型

```
┌──────────────────────────────────────────────────────────────────────────┐
│                    纵深防御模型 (Defense in Depth)                        │
├──────────────────────────────────────────────────────────────────────────┤
│  ① 传输层    TLS 1.2+  +  证书固定  +  mTLS(内部)  +  HSTS              │
│  ② 应用层    JWT / RBAC  +  字段级脱敏(显示/导出/API/日志)              │
│  ③ 数据层    列级加密  +  TDE  +  SSE(MinIO)  +  备份加密               │
│  ④ 端侧层    Keychain/Keystore  +  SQLCipher  +  设备绑定密钥           │
│  ⑤ 密钥层    信封加密(CMK→KEK→DEK)  +  定期轮换  +  访问审计           │
│                                                                          │
│  兜底原则: 任一层失效时，其余层仍能阻止敏感数据泄露。                    │
└──────────────────────────────────────────────────────────────────────────┘
```

---

## 2. 数据分类与分级

### 2.1 数据敏感度分级

| 等级 | 定义 | 传输要求 | 存储要求 | 访问控制 | 示例 |
|------|------|----------|----------|----------|------|
| **L4 高度敏感** | 泄露即造成账户/资金/隐私重大损害 | TLS 1.2+ 加密传输，禁止缓存明文 | 强制静态加密（列级/AES-256） | 仅最小权限 + 双人审批 | 密码哈希、支付令牌、银行卡/CVV、提现账户信息 |
| **L3 敏感** | 可定位到个人或含个人身份信息 | TLS 1.2+ 加密传输 | 静态加密或脱敏存储 | 按角色授权 + 审计 | 邮箱、手机号、地址、GPS 坐标、Refresh Token |
| **L2 内部** | 仅限内部或特定用户可见 | TLS 1.2+ 加密传输 | 无强制加密要求 | 需登录/角色 | 训练记录、训练坐标关键点、订单金额、用户画像 |
| **L1 公开** | 可公开放出的内容 | HTTPS 即可 | 无加密要求 | 公开 | 姿势名称/描述/预览图、市场热度统计 |

> 分级采用"就高不就低"原则：某字段同时命中多等级特征时，取最高等级（见 Section 4.7）。

### 2.2 典型字段归类

| 字段 | 所在表/数据 | 等级 | 存储形态 | 加密要求 |
|------|-------------|------|----------|----------|
| `password_hash` | users | L4 | bcrypt 单向哈希 | 禁止可逆；bcrypt cost ≥ 10 |
| `token_hash` | refresh_tokens | L4 | SHA-256 哈希 | 不可逆，禁止明文 |
| `account_info` | withdrawals | L4 | JSONB 密文 | AES-256-GCM 信封加密（见 Section 6.1） |
| `payment_token` | 支付网关请求 | L4 | 仅内存透传 | 不入库、不入日志，网关侧令牌化 |
| `email` / `phone` | users | L3 | 明文（索引需查询） | 查询/显示/导出一律脱敏 |
| `buyer_ip` / `user_agent` | orders | L3 | 明文 | 日志/导出脱敏，保留粒度到省/网段 |
| GPS 坐标 | 用户定位数据 | L3 | 明文 | 显示/导出网格化（500m），日志禁止 |
| 17 关键点坐标 | 训练记录 `keypoint_snapshot` | L2 | 明文 | 仅存统计值；快照不上传云端（见 §1.2 数据最小化） |
| `match_score` / 偏差计数 | 训练记录 | L2 | 明文 | 无 PII，可留存 |

---

## 3. 传输加密

### 3.1 TLS 版本与套件（Edge-Cloud-Protocol-Specs §1.2）

| 项 | 规范 |
|----|------|
| 最低版本 | **TLS 1.2**（生产强制）；TLS 1.3 优先启用 |
| 禁用协议 | SSLv3 / TLS 1.0 / TLS 1.1 |
| 优先套件 | `TLS_AES_128_GCM_SHA256`、`TLS_AES_256_GCM_SHA384`（TLS1.3）；`ECDHE-ECDSA-AES128-GCM-SHA256`（TLS1.2） |
| 禁用套件 | CBC 套件、RC4、3DES、弱 DH（< 2048 位）、`aNULL` / `eNULL` |
| 证书链 | RSA-2048 或 ECDSA-P-256 及以上，有效期 ≤ 398 天，自动续签 |
| SNI/ALPN | SNI 强制；ALPN 仅允许 `h2` / `http/1.1` |

**API Gateway TLS 配置示例**：

```yaml
# ingress-nginx annotations (K8s)
annotations:
  nginx.ingress.kubernetes.io/ssl-protocols: "TLSv1.2 TLSv1.3"
  nginx.ingress.kubernetes.io/ssl-ciphers: >-
    ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256
  nginx.ingress.kubernetes.io/ssl-prefer-server-ciphers: "true"
  nginx.ingress.kubernetes.io/hsts: "true"
  nginx.ingress.kubernetes.io/hsts-preload: "true"
  nginx.ingress.kubernetes.io/force-ssl-redirect: "true"
```

### 3.2 证书固定 (Certificate Pinning)

| 平台 | 固定对象 | 实现要点 |
|------|----------|----------|
| **iOS** | 域 RSA/ECDSA SPKI 公钥哈希 | 固定 2 个备份公钥哈希（主 + 轮换备用），TLS 握手前校验 `SecTrustEvaluateWithError` |
| **Android** | Network Security Config `pin-set` | `domain-config` + `pin` SHA-256 哈希，禁用用户 CA 信任链 |
| **端云校验** | 证书有效期 + 版本 | 客户端内置固定密钥列表，服务端证书续签需客户端灰度升级 |

- 固定值为**公钥哈希**而非证书指纹，避免证书轮换导致全端失效
- 轮换策略：至少提前 90 天发布新固定哈希到客户端，双哈希并存一段窗口后再移除旧值
- 证书固定仅用于客户端信任服务端；**不要**对 API 内部服务禁用证书校验

### 3.3 mTLS（内部服务通信）

| 场景 | 方案 |
|------|------|
| 服务网格 | 集群内服务间默认 mTLS（SPIFFE/SPIRE 签发工作负载证书，TTL 24h 自动轮换） |
| 数据中间件 | PostgreSQL / Redis / Kafka / ES 仅接受 mTLS 连接，证书由私有 CA 签发 |
| 网络策略 | `smartpose-data` 命名空间按端口白名单只对 `smartpose-core` 开放（Deployment §2.2） |

### 3.4 WebSocket 加密

- 全部 WebSocket 走 **wss://**，端点 `wss://api.smartpose.com/ws/sync`（Edge-Cloud-Protocol-Specs §6.1）
- 首包校验 `token` 即 JWT，连接建立后按 `session_id` 维护；心跳 30s（§6.4）
- **禁止** `ws://` 明文降级；网关对升级请求强制 TLS，未满足直接拒绝

### 3.5 HSTS

| 项 | 值 |
|----|-----|
| `Strict-Transport-Security` | `max-age=31536000; includeSubDomains; preload` |
| 生效范围 | `api.smartpose.com` 及全部子域 |
| 提交 Preload | 加入 HSTS preload list，杜绝首次访问 HTTP 降级 |

---

## 4. 数据脱敏

### 4.1 脱敏原则

- **不可逆优先**：能哈希不掩码，能掩码不替换；任何脱敏输出不得由算法反向还原明文
- **保留可辨识度**：掩码保留必要的首/尾字符，保证用户可自认（如 `138****5678`）
- **源头执行**：脱敏在数据出口（控制器序列化 / 日志编码器 / 导出器）统一执行，业务代码不得自行拼接明文
- **规则集中**：脱敏规则集中在独立模块（`smartpose-common:masking`），一处变更全局生效

### 4.2 字段级脱敏规则表

| 字段 | 等级 | 算法 | 规则 | 明文 → 脱敏示例 |
|------|------|------|------|------------------|
| **邮箱** | L3 | 掩码 | 保留首字符与域名后缀，主体掩码 | `wangfang@example.com` → `w***@example.com` |
| **手机号** | L3 | 掩码 | 保留前 3 后 4 | `13812345678` → `138****5678` |
| **姓名** | L3 | 掩码 | 单字名保留首字，双字以上保留首尾 | `王芳` → `王*` |
| **地址** | L3 | 掩码/替换 | 省市区保留，街道门牌掩码 | `北京市朝阳区望京SOHO T1` → `北京市朝阳区******` |
| **银行卡号** | L4 | 掩码 | 保留末 4 位 | `6222020200123456` → `**** **** **** 3456` |
| **CVV** | L4 | 替换 | 一律替换为 `***` | `123` → `***` |
| **支付令牌** | L4 | 哈希 | SHA-256(令牌 + 域名盐)，仅可比对 | `pm_live_x7...` → `sha256:9f2c...`（日志中 `pm_***`） |
| **GPS 坐标** | L3 | 替换/网格化 | 500m 网格取格心（Geohash 前 5 位） | `(116.3974, 39.9088)` → `wtw3s` |
| **关键点坐标** | L2 | 掩码/舍入 | 保留 2 位小数，仅用于统计 | `(0.5013, 0.1577)` → `(0.50, 0.16)` |
| **身份证号** | L4 | 掩码 | 保留前 6 后 4 | `110101199001011234` → `110101********1234` |
| **IP 地址** | L3 | 掩码 | 保留网段 | `203.0.113.42` → `203.0.113.***` |

> 哈希类脱敏统一使用 `SHA-256(明文 ‖ 域名盐)`，盐每季度轮换，防彩虹表；掩码类规则由 `MaskingJsonProvider` 在输出侧统一执行（Structured-Logging-Format §6.2）。

### 4.3 日志脱敏

- 遵循 [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) Section 6 全量要求：`message`/`business` 经 `MaskingJsonProvider` 编码前正则脱敏
- 关键字黑名单：`password` / `token` / `refresh_token` / `authorization` / `card_number` / `cvv` / `lat` / `lng` / `email` / `phone` 命中即脱敏或丢弃
- **禁止记录清单**（§6.4）：摄像头原始帧、关键点全量快照、密码、支付令牌、精确 GPS —— 日志一律不落

### 4.4 显示脱敏（UI）

| 场景 | 要求 |
|------|------|
| 账户页邮箱/手机号 | 默认掩码显示，点击"查看完整"需二次认证（密码或验证码） |
| 创作者提现账户 | 管理后台默认掩码，展开明细需 ADMIN + 审计 |
| 订单支付信息 | 仅显示支付方式与末 4 位，完整令牌永不回传 |

### 4.5 导出脱敏

| 导出目标 | 数据范围 | 脱敏要求 |
|----------|----------|----------|
| 管理员 CSV/Excel 导出 | 用户列表、订单列表 | 邮箱/手机号/地址/IP 掩码；支付信息仅 `payment_method` |
| 分析报表 | 创作者报表 | 不含 PII，仅聚合统计值 |
| 日志/告警下载 | 排障导包 | 预置脱敏过滤，敏感字段输出 `***` |

### 4.6 API 响应脱敏

- 用户信息类接口（`GET /users/me`）按登录态决定完整/掩码：本人+认证返回完整，其余返回掩码
- 列表类接口默认返回掩码字段；明细需权限提升接口单独提供
- 响应层通过统一 `ResponseBodyAdvice` 拦截序列化，任何控制器无法绕过

### 4.7 脱敏优先级

```
发生规则冲突时，按以下优先级取"更严格"结果：

  ① 数据等级最高者优先（L4 > L3 > L2 > L1）
  ② 脱敏算法强度：替换 > 哈希 > 掩码（不可逆性递减）
  ③ 输出场景敏感度：导出/日志 > API > 显示（本人可回显）
  ④ 字段用途：支付/凭证类 > 联系方式 > 位置 > 行为统计
```

---

## 5. 密钥管理

### 5.1 密钥层次（信封加密）

```
┌──────────────────────────────────────────────────────────────┐
│ 主密钥 (CMK / Root Key)   存放在 KMS/Vault，物理隔离，不离开HSM │
│        │ GenerateDataKey(每次使用)                             │
│        ▼                                                     │
│ 数据密钥 (DEK)             用于实际 AES-256-GCM 加解密         │
│        │ 密文 DEK + 明文 DEK（仅内存存活，用完即弃）            │
│        ▼                                                     │
│ 业务密文                   密文数据 + 密文DEK + 版本头          │
│ 存储格式:  [version:1][IV:12B][GCM Tag:16B][Ciphertext]       │
└──────────────────────────────────────────────────────────────┘
```

- 信封加密：每次写入 `GenerateDataKey` 生成新 DEK，用 CMK 包裹；密文与密文 DEK 一起落库，明文 DEK 仅存在于内存
- 版本头 `v1:` 前缀携带密钥版本，支持无缝轮换（旧版本仍可解密）

### 5.2 密钥存储选型

| 方案 | 适用 | 说明 |
|------|------|------|
| **云 KMS**（KMS） | 生产主密钥 | 硬件安全模块（HSM）托管，`GenerateDataKey` / `Decrypt` 按 API 调用审计 |
| **HashiCorp Vault** | 云外/混合 | 提供动态密钥、`transit` 引擎做信封加密，AppRole/K8s 认证 |
| **K8s Secrets + 环境变量** | 仅 dev | 只存非敏感配置，**禁止**存放 CMK/DEK 明文 |

> 选型结论：生产统一使用云 KMS 托管 CMK；Vault 作为备选与密钥签发（服务间 mTLS 证书）来源。DEK 永不落盘明文。

### 5.3 密钥轮换周期表

| 密钥类型 | 轮换周期 | 轮换方式 | 失效策略 |
|----------|----------|----------|----------|
| CMK（主密钥） | 每 12 个月 | KMS 轮换（自动） | 新旧 CMK 并存 ≥ 90 天，旧版本仅解密不加密 |
| DEK（数据密钥） | 每次加密操作新生成 | 信封加密天然轮换 | 历史密文用旧 DEK 解密，必要时重加密迁移 |
| TLS 服务证书 | ≤ 398 天 | Let's Encrypt / 私有 CA 自动续签 | 提前 30 天告警，到期自动替换 |
| JWT 签名密钥 (RS256) | 每 6 个月 | 双密钥并存（`kid` 切换） | 旧密钥签名 token 在剩余有效期仍可验签 |
| 端侧设备密钥 | 随 App 重装/登出 | 设备内重新生成 | 旧密钥立即作废，云端吊销关联设备 |

### 5.4 访问控制与审计

| 控制项 | 规范 |
|--------|------|
| 最小权限 | KMS/Vault 密钥按"服务 × 动作"最小授权；`Decrypt` 仅数据面服务可调 |
| 双人审批 | CMK 导入/导出、轮换、授权变更需 2 名管理员审批 |
| 审计 | 所有 `GenerateDataKey` / `Decrypt` / 权限变更记录审计日志，留存 ≥ 180 天 |
| 密钥泄露响应 | 检测到泄露立即轮换受影响密钥，并触发灾难恢复预案（Disaster-Recovery §5） |

---

## 6. 静态加密

### 6.1 数据库列级加密（PG16）

**withdrawals.account_info（L4，JSONB 密文）**：

```sql
-- 创建扩展（仅安装一次）
CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- 方案 A：应用层信封加密（推荐）
-- 写入：Market Service 调 KMS GenerateDataKey → AES-256-GCM 加密账户信息 →
--       JSONB 存储格式 {"enc":"v1:<base64(iv|tag|cipher)>","key_ref":"kms/cmk-svc-1"}
INSERT INTO withdrawals (creator_id, amount, account_info)
VALUES ($1, $2,
        jsonb_build_object(
          'enc', $3,                 -- v1:<base64(iv|tag|cipher)>
          'key_ref', 'kms/cmk-svc-1' -- 供解密定位密钥版本
        ));

-- 查询解密（仅 Market Service 内，通过服务接口暴露，不直接开放 DB 解密）
-- 密文 → Decrypt(cmk) → 还原账户信息；应用层严禁 SELECT 到日志
```

**users.password_hash（L4，bcrypt）**：

```sql
-- 注册/改密时生成 bcrypt 哈希，cost ≥ 10
INSERT INTO users (email, password_hash)
VALUES ($1, crypt($2, gen_salt('bf', 10)));

-- 登录校验
SELECT 1 FROM users
WHERE email = $1 AND password_hash = crypt($2, password_hash);
```

**refresh_tokens.token_hash（L4，SHA-256）**：

```sql
-- 签发时仅存 SHA-256(token) 密文哈希，明文 token 只回传客户端
INSERT INTO refresh_tokens (user_id, token_hash, expires_at)
VALUES ($1, encode(digest($2, 'sha256'), 'hex'), $3);
```

### 6.2 TDE（透明数据加密）

| 层级 | 方案 |
|------|------|
| **云盘/存储卷加密** | 数据节点云盘默认加密（如 EBS/PD 加密），托管于云 KMS，透明无侵入 |
| **表空间加密** | 可选 `pg_tde` 或云托管 PG 的透明加密，对冷热数据统一覆盖 |
| **ES 索引加密** | ES 8.10 静态加密（节点级） + 敏感字段 `source` 掩码化索引 |

### 6.3 对象存储 SSE（MinIO）

| 项 | 规范 |
|----|------|
| 桶策略 | 全部桶默认 **SSE-S3 / SSE-KMS**（AES-256），服务端加密 |
| 访问 | 私有桶 + 预签名 URL（`expires_in=3600s`，Edge-Cloud-Protocol-Specs §5.1） |
| 敏感资产 | 创作者资质文件、提现凭证等 L4 文件加桶级 KMS 密钥隔离 |
| 完整性 | 上传/下载校验 `checksum`（sha256），防篡改 |

### 6.4 备份加密

- 数据库与对象存储备份采用 **每日快照 + 异地复制**（Deployment §9.3、Disaster-Recovery §5）
- 快照与归档对象均以备份专用 CMK 加密（AES-256），密钥与生产库分离管理
- 恢复演练同时验证解密链路；备份集不在任何非加密介质留存明文

### 6.5 Redis 敏感值加密

| 数据 | 处理 |
|------|------|
| 用户 Session、token 缓存 | 值经 AES-256-GCM 加密后写入，读取时解密 |
| 热门姿势详情缓存 | 非敏感，明文（命中即脱敏后返回） |
| 限流计数、幂等键 | 非敏感，明文 |

> 密钥为 KMS DEK 派生，Redis 服务本身不持有明文密钥；`maxmemory-policy allkeys-lru` 不变（Deployment §5.2）。

### 6.6 Kafka 敏感 topic 加密

| topic | 敏感度 | 措施 |
|-------|--------|------|
| `order.completed` | L2（含 order_id） | topic 级 ACL + broker TLS；载荷含 `payment_method` 脱敏 |
| `withdrawal.requested` | L3/L4（含提现上下文） | **消息级加密**：payload 用 DEK AES-256-GCM 加密，消费端解密 |
| `user.registered` / `training.completed` | L2 | 仅含非敏感统计字段，ACL 控制 |

- Kafka 3.6 服务端启用 TLS/mTLS，broker 间加密复制
- 消息级加密仅用于 L3/L4 载荷，与静态 topic 权限双保险

---

## 7. 端侧加密

### 7.1 本地安全存储（Keychain / Keystore）

| 平台 | 存储 | 数据 |
|------|------|------|
| **iOS** | Keychain（`kSecClassGenericPassword`，`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`） | Refresh Token、设备密钥、离线包密钥 |
| **Android** | Android Keystore（硬件背书 Key） | Refresh Token、设备密钥、SQLCipher 主密钥 |
| **双平台** | 禁止明文存 Token 于 NSUserDefaults / SharedPreferences / MMKV | — |

### 7.2 SQLite 加密

- 端侧 SQLite 使用 **SQLCipher**（AES-256，PRAGMA `cipher_page_size=4096`）
- 数据库密钥来自 Keychain/Keystore，经内存派生，不写盘、不入日志
- 训练记录（L2）默认落 SQLCipher 库；离线包姿势数据（L2）校验 checksum 后缓存

### 7.3 端侧密钥生成与设备绑定

| 项 | 规范 |
|----|------|
| 密钥生成 | 设备内 Keystore/Secure Enclave 生成非导出密钥，私钥永不出设备 |
| 设备绑定 | 端侧 DEK 以设备公钥包裹（Key Wrap），换机迁移走云端重发，不支持裸拷贝 |
| 生命周期 | 登出/卸载即作废旧设备密钥，服务端吊销设备关联（refresh_tokens.device_id） |
| 摄像头数据 | 原始帧仅端内存，**永不上传**（Data-Flow §2.1；Privacy-OnDevice-Camera-Policy §3.1） |

---

## 8. 审计与合规

### 8.1 加密配置审计

| 审计项 | 频率 | 工具/口径 |
|--------|------|-----------|
| 公网 TLS 版本与套件 | 每周 | `sslscan` / `nmap --script ssl-enum-ciphers`，检测 TLS1.0/1.1 零容忍 |
| 证书有效期 | 每日 | 监控有效期 ≤ 30 天告警（Prometheus 黑盒探针） |
| 密钥轮换状态 | 每月 | KMS/Vault 密钥版本与轮换日志核对 |
| 数据库加密配置 | 每季度 | 核对列级密文占比、TDE/云盘加密开关、`pgcrypto` 使用规范 |
| KMS 权限与审计 | 每季度 | 最小授权复核，导出访问审计报表 |

### 8.2 脱敏回归测试

| 用例 | 输入 | 期望输出 | 归属 |
|------|------|----------|------|
| 邮箱掩码 | `wangfang@example.com` | `w***@example.com` | `smartpose-common:masking` 单测 |
| 手机号掩码 | `13812345678` | `138****5678` | 同上 |
| 支付令牌日志 | `payment_token=pm_live_x7` | 日志输出 `pm_***` | 日志集成测试 |
| GPS 网格化 | `(116.3974, 39.9088)` | `wtw3s` | API 响应测试 |
| 导出脱敏 | 用户列表 CSV | 邮箱/手机号全部掩码 | 导出器测试 |
| 日志禁止清单 | 关键点全量快照 | 仅统计值输出 | 日志黑名单测试 |

> 脱敏规则与日志关键字黑名单变更必须配套回归测试，纳入 CI 门禁（参考 [Load-And-Stress-Testing-Suite](./Load-And-Stress-Testing-Suite.md)）。

### 8.3 合规映射

| 法规 | 对应条款 | SmartPose 落地 |
|------|----------|----------------|
| **GDPR** | Art. 5(1)(f)、Art. 25、Art. 32（保密性/默认保护/安全处理） | 数据最小化、传输/静态加密、脱敏输出、访问审计 |
| **CCPA/CPRA** | §1798.100、§1798.130（知情权/出售限制/安全义务） | 用户可导出/删除个人数据，脱敏展示，加密存储 |
| **个保法** | 第 28 条（安全措施）、第 51 条（加密/去标识化义务） | 分级加密、去标识化、PII 脱敏、最小必要收集 |
| **通用原则** | 留存期限、删除权 | 日志 14 天（Structured-Logging §8.2）、数据留存到期删除 |

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Security Team |

---

*本文档是 SmartPose 质量与安全批次的数据加密与脱敏核心规范，数据流与敏感字段分布请参考 [Data-Flow-And-State-Topology](../02-ARCH/Data-Flow-And-State-Topology.md) Section 3.1（云端数据流）与 Section 5.3（敏感字段分布），users/refresh_tokens/withdrawals 表结构请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2.2 与 Section 2.4，传输层 HTTPS/证书固定/WebSocket 约束请参考 [Edge-Cloud-Protocol-Specs](../02-ARCH/Edge-Cloud-Protocol-Specs.md) Section 1.2 与 Section 6.1，日志侧脱敏落地请参考 [Structured-Logging-Format](../04-OPER/Structured-Logging-Format.md) Section 6（敏感信息脱敏），备份与快照策略请参考 [Deployment-And-Resource-Limits](../04-OPER/Deployment-And-Resource-Limits.md) Section 9.3（持久卷与备份）与 [Disaster-Recovery-And-MultiAZ](../06-NONF/Disaster-Recovery-And-MultiAZ.md) Section 5（备份与快照），认证与 JWT 安全请参考 [OAuth2-JWT-Authentication-RBAC](./OAuth2-JWT-Authentication-RBAC.md) Section 4.1（JWT认证流程），本地数据处理原则请参考 [Privacy-OnDevice-Camera-Policy](./Privacy-OnDevice-Camera-Policy.md) Section 3.1（本地数据处理原则）。*
