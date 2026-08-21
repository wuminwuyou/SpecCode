# SmartPose - 运维与部署：容器镜像构建规范

**文档版本**: v1.0
**最后更新**: 2026-08-21
**文档状态**: ✅ 已批准
**关联文档**:
- [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) — Section 2 (微服务详细设计), Section 5 (部署与扩展策略)
- [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) — Section 3.4 (部署与运维选型)
- [Integration-And-Contract-Testing](../05-QUAL/Integration-And-Contract-Testing.md) — Section 3 (集成测试), Section 4 (契约测试)
- [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) — Section 2.2 (命名空间), Section 2.3 (环境差异矩阵), Section 3.1 (K8s资源限制), Section 8.3 (探针与生命周期)
- [Memory-And-GC-Tuning](./Memory-And-GC-Tuning.md) — Section 3.1 (JVM堆内存配置)
- [Prometheus-Grafana-Metrics](./Prometheus-Grafana-Metrics.md) — Section 5 (日志采集与告警)
- [Structured-Logging-Format](./Structured-Logging-Format.md) — Section 3 (日志格式)

---

## 1. 概述

### 1.1 文档目的

本文档定义 SmartPose 云端后端全部 8 个微服务（Gateway / Auth / User / Pose / Market / Sync / Analytics / Notification）容器镜像的构建、仓库、安全与发布规范，确保：

- 镜像**不可变**：同一 tag 或 digest 永不改变，可复现、可回滚
- 镜像**最小化**：运行时仅含 JRE 与应用产物，不含构建工具与源码
- 镜像**安全**：非 root 运行、漏洞扫描阻断、SBOM 可追溯、签名可验证
- 构建**可复现**：多阶段构建 + 依赖锁定，CI 产物经镜像仓库流转

### 1.2 镜像构建核心原则

| 原则 | 说明 |
|------|------|
| **不可变** | tag 与内容一一对应，禁止覆盖；部署一律按 digest 拉取（Deployment §2.3） |
| **最小化** | 多阶段构建，运行时镜像仅保留 JRE 与 fat jar，大小受 §4.3 预算约束 |
| **非 root** | 镜像内固定 `USER 10001`，与 Pod `securityContext.runAsNonRoot` 一致 |
| **安全左移** | 漏洞扫描、SBOM、签名在 CI 阶段完成，critical 阻断发布（见 §5） |
| **可复现** | 构建镜像版本固定、依赖锁定、构建缓存可审计 |

### 1.3 适用范围与边界

- 适用于云端后端 8 个 Java Spring Boot 微服务（spring-boot fat jar，Java-Spring-Backend-Style §3）。
- 有状态中间件（PostgreSQL/Redis/Kafka 等）遵循上游官方镜像规范，仅做受控封装；边缘端（Android）产物不纳入本规范。

---

## 2. 镜像仓库与命名规范

### 2.1 Harbor 项目结构

镜像仓库主选 **Harbor**（内网），备选 AWS ECR（Cloud-Backend-Stack-Selection §3.4）。Harbor 按项目隔离，项目内按服务建立仓库：

```
harbor.smartpose.local
├── smartpose/         # 业务镜像：gateway / auth / user / pose / market / sync / analytics / notification
├── smartpose-base/    # 基础镜像缓存（私有）：eclipse-temurin-17-jre / distroless-java17
└── smartpose-cicd/    # CI 工具镜像：Trivy / Syft / cosign / buildx
```

**安全要求**：`smartpose/` 与 `smartpose-base/` 均为私有项目，仅集群与 CI 机器人账号（`ci-bot@smartpose`）可拉取；公网不可直接访问，集群内经白名单访问。

### 2.2 命名规则

| 项 | 规则 | 示例 |
|----|------|------|
| 镜像名 | `harbor.smartpose.local/{项目}/{服务名}` | `harbor.smartpose.local/smartpose/pose-service` |
| 服务名 | 与 Deployment 名一致（`{service-name}`） | `auth-service` |
| tag | 按 §2.3 策略 | `release-1.2.3` |
| 基础镜像 | `smartpose-base/{上游名}` | `smartpose-base/eclipse-temurin-17-jre` |

### 2.3 Tag 策略（与 Deployment §2.3 对齐）

| 环境 | Tag 格式 | 示例 | 可变性 | 说明 |
|------|----------|------|--------|------|
| **dev** | `dev-{commit}` | `dev-a1b2c3d` | 不可变 | 每 commit 唯一，随流水线构建 |
| **staging** | `staging-{commit}` | `staging-f9e8d7c` | 不可变 | 集成测试 / 压测使用 |
| **prod** | `release-{version}` | `release-1.2.3` | 不可变 | semver `MAJOR.MINOR.PATCH` |
| `latest` | 禁止生产使用 | — | 浮动 | 仅允许在 dev 项目内联调 |

**强制约束**：tag 一律**不可变**，覆盖推送到 Harbor 时被拒绝（§2.4 不可变 tag 规则）；prod 仅接受 `release-{semver}`，`dev-*` / `staging-*` 禁止进入生产集群；部署以 **digest（`@sha256:...`）** 拉取，tag 仅为人类可读别名（§5.3）。

### 2.4 镜像保留策略（Harbor Retention）

| 项目 | 保留规则 | 清理触发 |
|------|----------|----------|
| `smartpose/`（dev） | 每仓库最近 30 个 `dev-*` | 每 7 天 |
| `smartpose/`（staging） | 每仓库最近 60 个 `staging-*` | 每 7 天 |
| `smartpose/`（release） | 最近 20 个 `release-*` + 全部在用 | 每 7 天 |
| `smartpose-base/` | 最近 2 个上游补丁版本 | 每月 |
| untagged 镜像 | 全部清理（Harbor GC） | 每 7 天 |

**不可变 tag 规则**：对 `smartpose/` 启用 Harbor Immutable Tag Rule，匹配 `release-*` / `dev-*` / `staging-*`，覆盖推送一律拒绝并告警。

---

## 3. 镜像构建规范

### 3.1 多阶段构建 Dockerfile 模板

所有微服务共用同一模板，仅 `SERVICE_NAME` 参数不同：

```dockerfile
# syntax=docker/dockerfile:1.5
# SmartPose 镜像构建模板（多阶段）：--build-arg SERVICE_NAME=<service-name>
ARG SERVICE_NAME=app

# ---------- 阶段 1：构建（builder）----------
FROM maven:3.9-eclipse-temurin-17 AS builder
WORKDIR /build
# 先拷构建描述文件（依赖不变则缓存层复用），再拉依赖（BuildKit 缓存加速）
COPY pom.xml ./
RUN --mount=type=cache,target=/root/.m2 \
    mvn -B -q dependency:go-offline
COPY src ./src
RUN --mount=type=cache,target=/root/.m2 \
    mvn -B -q clean package -DskipTests

# ---------- 阶段 2：运行（runtime）----------
FROM eclipse-temurin:17-jre AS runtime
ARG SERVICE_NAME=app
LABEL org.opencontainers.image.title="${SERVICE_NAME}" \
      org.opencontainers.image.source="https://gitlab.smartpose.local/smartpose/${SERVICE_NAME}" \
      org.opencontainers.image.version="${VERSION:-dev}" \
      org.opencontainers.image.revision="${GIT_COMMIT_SHA}" \
      org.opencontainers.image.created="${BUILD_TIMESTAMP}" \
      app.smartpose.owner="cloud-backend"
# 非 root（UID 10001 与 Pod securityContext 一致）；仅拷贝构建产物
USER 10001
WORKDIR /app
COPY --from=builder --chown=10001:10001 /build/target/${SERVICE_NAME}.jar /app/app.jar
ENV TZ=Asia/Shanghai
EXPOSE 8080
# 无 shell 入口，兼容 Temurin 与 distroless 两类基础镜像（见 §4）
ENTRYPOINT ["java", "-XX:MaxRAMPercentage=50.0", "-XX:+UseContainerSupport", "-jar", "/app/app.jar"]
```

### 3.2 非 root 用户约定

| 层 | 约定 |
|----|------|
| 镜像内 | `USER 10001`，工作目录归 UID 10001（`COPY --chown=10001:10001`） |
| K8s 侧 | `securityContext: { runAsNonRoot: true, runAsUser: 10001, allowPrivilegeEscalation: false, capabilities: { drop: [ALL] } }` |
| 禁止 | 任何微服务以 `root` / UID 0 运行，禁止特权容器 |

### 3.3 分层优化

| 优化 | 实现 | 收益 |
|------|------|------|
| **先拷依赖后拷应用** | `COPY pom.xml` → 拉依赖 → `COPY src` → 打包 | 依赖不变时复用缓存层，避免全量重构建 |
| **依赖缓存挂载** | `RUN --mount=type=cache,target=/root/.m2` | Maven 仓库跨构建复用，不落镜像层 |
| **构建缓存推送** | CI 将缓存写入 registry（`--cache-to type=registry`，§7.2） | 跨 Runner 共享层缓存 |

### 3.4 安全基线

- 运行时**仅保留** JRE + fat jar；禁用 debug 端口，不安装任何包管理器，不包含密钥/凭据（§5.4）。
- 基础镜像版本固定（digest 锁定），随上游补丁更新（§8.4）。

---

## 4. 基础镜像选型

### 4.1 Eclipse Temurin 17-jre vs Distroless 对比

| 维度 | `eclipse-temurin:17-jre` | `gcr.io/distroless/java17-debian12` |
|------|---------------------------|--------------------------------------|
| JRE | OpenJDK 17（Temurin） | OpenJDK 17（Debian 构建） |
| shell / 包管理器 | 有 | 无（最小运行时） |
| 攻击面 | 较大（含调试工具） | 最小（无 shell / 无包管理器） |
| 排障 | 高（`docker exec` 排查） | 低（需挂载工具或依赖探针） |
| tzdata / CA 证书 | ✅ 内置 | ✅ 内置 |
| 压缩体积（基础层） | ~85MB | ~78MB |

### 4.2 最终建议

| 场景 | 基础镜像 |
|------|----------|
| **默认生产 + dev/staging** | `eclipse-temurin:17-jre`（含 tzdata 与 CA 证书，Spring Boot 官方默认，排障友好） |
| **生产加固**（推荐 Gateway / Auth） | `gcr.io/distroless/java17-debian12`（无 shell，攻击面最小；仅需替换 `FROM` 行，`ENTRYPOINT` 无 shell 依赖） |
| 备用（体积最优先） | `eclipse-temurin:17-jre-alpine`（无 tzdata 需手动安装，暂不作为默认） |

**distroless 运行阶段**（替换 §3.1 模板中的 `FROM` 与 `ENTRYPOINT` 行即可）：

```dockerfile
FROM gcr.io/distroless/java17-debian12 AS runtime
USER 10001
WORKDIR /app
COPY --from=builder --chown=10001:10001 /build/target/${SERVICE_NAME}.jar /app/app.jar
ENV TZ=Asia/Shanghai
EXPOSE 8080
ENTRYPOINT ["java", "-XX:MaxRAMPercentage=50.0", "-XX:+UseContainerSupport", "-jar", "/app/app.jar"]
```

### 4.3 镜像大小预算

> 统一按**压缩传输体积**（`docker pull` 传输字节）计量，由 CI 大小检查 job 强制执行。

| 指标 | 预算上限 | 参考实测 |
|------|----------|----------|
| **运行时镜像**（含应用层） | **≤ 150MB** | Temurin 17-jre + jar ≈ 95–125MB；distroless + jar ≈ 90–120MB |
| **全量构建镜像**（builder 阶段） | **≤ 500MB** | maven + 依赖缓存 ≈ 300–450MB |

超出预算需运维评审豁免；CI 中 `docker image inspect --format '{{.Size}}'` 校验，超限即失败。

---

## 5. 镜像安全

### 5.1 漏洞扫描（Trivy / Syft）

| 阶段 | 工具 | 执行时机 | 处置 |
|------|------|----------|------|
| **CI 构建后** | Trivy | 每次构建 | critical 阻断（`--exit-code 1`）；high 告警 |
| **Harbor 入库** | Harbor 内置 Scanner | push 后自动扫描 | critical 标记不可用，阻断部署 |
| **周期重扫** | Harbor 定时任务 | 每 7 天 | 新发现 critical → 通知 + 24h 修复计划 |

**扫描阻断阈值**：

| 级别 | CVSS | 阻断策略 |
|------|------|----------|
| **Critical** | ≥ 9.0 | **阻断发布**（全环境）；已部署 → 24h 内评估回滚/修复 |
| **High** | 7.0 – 8.9 | 阻断 prod 发布（人工审批可豁免）；dev/staging 告警 |
| **Medium** | 4.0 – 6.9 | 告警，30 天内修复 |
| **Low** | < 4.0 | 记录跟踪 |

> CI 扫描命令与阈值见 §7.1 `scan` job 示例。

### 5.2 SBOM 生成

- 使用 **Syft** 生成 CycloneDX/SPDX 格式 SBOM，以 **OCI artifact** 附着于镜像（`cosign attach sbom` / `oras push`），Harbor 原生展示；同时归档至 GitLab 制品库 + 对象存储（MinIO/S3）。
- 用途：漏洞追踪、第三方 License 合规、构建溯源。

### 5.3 签名与溯源（cosign + 不可变 tag）

- 全部镜像经 **cosign** 签名（keyless OIDC 或 KMS 密钥），签名随镜像存储；部署一律按 **digest** 引用（`...@sha256:...`），`release-*` 启用不可变 tag 规则。
- 生产部署准入强制 `cosign verify`：签名合法 + 来源白名单（仅 `harbor.smartpose.local`）+ 禁止 `latest` + 非 root；K8s 侧由 Kyverno / OPA-Gatekeeper 强制镜像前缀、`runAsNonRoot=true`、`runAsUser=10001` 等策略。

### 5.4 密钥管理（禁止固化密钥）

| 禁止 | 允许 |
|------|------|
| 镜像层内固化 `.env` / 明文凭据 / jks / p12 / AK-SK / 连接串 | 配置外部化：K8s ConfigMap / Secret |
| 构建期凭据写入镜像层 | 运行期：K8s Secret + External Secrets Operator / Vault |

构建期密钥用 BuildKit **secret mount**，不写入任何镜像层：

```dockerfile
RUN --mount=type=secret,id=mvn_settings \
    mvn -B -s /run/secrets/mvn_settings clean package -DskipTests  # buildx --secret id=mvn_settings,src=$HOME/.m2/settings.xml
```

---

## 6. 健康检查与运行约定

### 6.1 探针约定（以 Deployment §8.3 为权威）

Dockerfile 内 `HEALTHCHECK` 仅作本地联调辅助（distroless 无 shell 不适用）；**K8s probe 是运行期唯一权威健康机制**：

| 探针 | 路径 | 参数 | 用途 |
|------|------|------|------|
| **Startup** | `/actuator/health/readiness` | 60s 间隔, failure=30 | 慢启动（JVM ~30s）避免误杀 |
| **Liveness** | `/actuator/health/liveness` | 10s 间隔, failure=3 | 进程存活 |
| **Readiness** | `/actuator/health/readiness` | 10s 间隔, failure=3 | 流量接入 |
| **preStop** | — | sleep 10s + 优雅停机 | 完成在途请求与 WebSocket 摘除 |

**应用侧约定**：Actuator 暴露 `health,info,metrics,prometheus`；启用 liveness/readiness 分组（`management.endpoint.health.probes.enabled=true`）；探针端点免鉴权但仅集群内网可达。

### 6.2 时区与时间数据

- 镜像统一 `ENV TZ=Asia/Shanghai`；基础镜像（Temurin / distroless）均内置 tzdata；JVM 时间 `-Duser.timezone=Asia/Shanghai`，与业务日志、App 端展示时区一致。
- 禁止依赖宿主机时区。

### 6.3 日志输出到 stdout（配合 Loki）

| 约定 | 说明 |
|------|------|
| 日志通道 | 仅输出 stdout/stderr，**禁止写文件**（磁盘配额内无文件日志） |
| 日志格式 | JSON 结构化（logback + logstash-encoder），见 Structured-Logging-Format §3 |
| 采集 | Loki 以 DaemonSet 抓取容器 stdout，保留 14 天（Deployment §6） |

### 6.4 JVM 参数注入约定

| 项 | 约定 |
|----|------|
| 镜像默认 | `ENTRYPOINT` 固化 `-XX:MaxRAMPercentage=50.0`（→ `-Xmx ≤ Memory Limit × 0.5`，Memory-And-GC-Tuning §3.1） |
| 环境注入 | 运行期经 `JAVA_TOOL_OPTIONS` 注入（JVM 原生读取，无 shell 依赖，distroless 兼容）；显式 `-Xmx` 覆盖 `MaxRAMPercentage` |
| 与 Deployment 对齐 | 各服务显式 `-Xmx` 以 Deployment §4.1 总表为准（Pose `512m`、Analytics `1g` 等） |
| 禁止 | 镜像内硬编码环境专属堆值；禁止外部 shell 展开注入 |

---

## 7. CI/CD 流水线集成

### 7.1 流水线总览（GitLab CI）

```
 Git push ─► GitLab CI（smartpose-cicd Runner）
     │ build → scan → sbom → sign → deploy（buildx / Trivy / Syft / cosign / kubectl by digest）
     ▼
 harbor.smartpose.local/smartpose/{service}:{tag}（不可变，OCI 多架构 manifest）
     ▼
 K8s 集群（smartpose-core）按 digest 拉取 + cosign 校验
```

```yaml
# .gitlab-ci.yml —— 镜像构建流水线（build → scan → sbom → sign → deploy）
stages: [build, scan, sbom, sign, deploy]

variables:
  HARBOR: harbor.smartpose.local
  IMAGE: "${HARBOR}/smartpose/${CI_PROJECT_NAME}"
  TAG: "${CI_COMMIT_REF_SLUG}-${CI_COMMIT_SHORT_SHA}"   # §2.3 tag 策略

build:                       # 多架构构建 + 推送
  stage: build
  image: docker:24
  services: [docker:24-dind]
  script:
    - docker buildx create --name smartpose --use
    - docker buildx build --platform linux/amd64,linux/arm64
        -t ${IMAGE}:${TAG}
        --cache-from type=registry,ref=${IMAGE}:buildcache
        --cache-to type=registry,ref=${IMAGE}:buildcache,mode=max
        --provenance=true --sbom=true --push .

scan:                        # 漏洞扫描：critical 阻断发布
  stage: scan
  image: aquasec/trivy:latest
  script:
    - trivy image --severity CRITICAL --ignore-unfixed --exit-code 1 ${IMAGE}:${TAG}
    - trivy image --severity HIGH --ignore-unfixed --format table ${IMAGE}:${TAG}

sbom:                        # SBOM 生成并附着
  stage: sbom
  image: anchore/syft:latest
  script:
    - syft scan ${IMAGE}:${TAG} -o cyclonedx-json > ${CI_PROJECT_NAME}-sbom.cdx.json
    - cosign attach sbom --sbom ${CI_PROJECT_NAME}-sbom.cdx.json ${IMAGE}:${TAG}

sign:                        # cosign 签名
  stage: sign
  image: gcr.io/projectsigstore/cosign:v2
  script:
    - DIGEST=$(docker buildx imagetools inspect --format '{{.Manifest.Digest}}' ${IMAGE}:${TAG})
    - cosign sign --key kms://smartpose/signing-key ${IMAGE}@${DIGEST}

deploy:                      # 按 digest 部署（staging）
  stage: deploy
  image: bitnami/kubectl:1.28
  script:
    - kubectl --namespace smartpose-core set image deployment/${CI_PROJECT_NAME}
        ${CI_PROJECT_NAME}-container=${IMAGE}@${DIGEST}
  environment: { name: staging }
  rules: [{ if: '$CI_COMMIT_BRANCH == "staging"' }]
```

### 7.2 缓存策略

| 缓存层 | 实现 | 失效时机 |
|--------|------|----------|
| Maven 依赖 | `--mount=type=cache`（BuildKit）+ GitLab `cache`（keyed by pom.xml） | pom.xml 变更 |
| Docker 层缓存 | `--cache-from/to type=registry,ref=${IMAGE}:buildcache` | 上游基础镜像 digest 变更 |
| 基础镜像 | Harbor **proxy cache** 缓存 Docker Hub / GCR | 上游发布新 tag |

### 7.3 多架构构建（amd64 / arm64）

- `docker buildx` 一次性产出 `linux/amd64,linux/arm64` OCI manifest list，Harbor 统一存储；当前节点池为 x86_64（Deployment §9.1），arm64 为边缘/未来节点演进预留。
- 运行时 `nodeSelector` 按架构打标，禁止混合调度。

### 7.4 镜像不可变与回滚

| 项 | 约定 |
|----|------|
| 不可变 | tag 唯一、不可覆盖（§2.4）；部署按 digest 引用，杜绝"同名不同内容" |
| 回滚 | 将 Deployment 指回上一已签名 digest；保留最近 5 个 `release-*` digest 清单；GitOps（Helm + Argo CD）以 digest 为版本锚点 |

---

## 8. 镜像治理

### 8.1 镜像清单审计

| 周期 | 动作 |
|------|------|
| 每周 | 导出集群在用镜像 digest（`kubectl get pods -o json`），与 registry 存量比对 |
| 每月 | 生成"在用 vs 废弃"报告，废弃清单送审后清理 |

### 8.2 废弃镜像清理

- Harbor Garbage Collection 每 7 天执行回收 untagged 层；Retention 规则（§2.4）按 tag 前缀保留，超量即清理。
- 清理前确认该 digest 未被集群引用，避免运行中 Pod 拉取失败。

### 8.3 Registry 配额

| 项 | 约定 |
|----|------|
| 项目配额 | `smartpose/` 100GB、`smartpose-base/` 50GB，Harbor 配额告警 |
| 告警阈值 | 使用率 > 80% 告警；> 90% 阻断推送并触发清理 |
| 成本归属 | 按服务 × 环境打标，月度镜像存储成本报表（Deployment §10.3） |

### 8.4 上游镜像更新策略

| 上游 | 更新节奏 | 流程 |
|------|----------|------|
| Temurin 17-jre / distroless | 每月安全补丁 | Renovate 跟踪 tag → staging 验证 → 全量重扫 → 灰度发布 |
| Maven 构建镜像 | 季度评审 | 锁定小版本，避免意外升级 |
| 扫描/签名工具 | 随 CVE 公告 | 立即升级并重扫存量镜像 |

**更新原则**：基础镜像走"新 tag → 新构建 → 新 digest"流程，旧镜像保留至 §2.4 保留期，不做原地覆盖。

---

## 9. 变更记录

| 日期 | 版本 | 变更内容 | 变更人 |
|------|------|----------|--------|
| 2026-08-21 | v1.0 | 初始版本创建 | Operations Team |

---

*本文档是 SmartPose 容器镜像构建、仓库、安全与发布流程的权威定义，微服务架构请参考 [Cloud-Backend-Microservices](../02-ARCH/Cloud-Backend-Microservices.md) Section 2（微服务详细设计），技术栈选型请参考 [Cloud-Backend-Stack-Selection](../03-ENGR/Cloud-Backend-Stack-Selection.md) Section 3.4（部署与运维选型），部署与资源限制请参考 [Deployment-And-Resource-Limits](./Deployment-And-Resource-Limits.md) Section 2.3（环境差异矩阵）与 Section 8.3（探针与生命周期），JVM 堆内存配置请参考 [Memory-And-GC-Tuning](./Memory-And-GC-Tuning.md) Section 3.1，集成与契约测试请参考 [Integration-And-Contract-Testing](../05-QUAL/Integration-And-Contract-Testing.md) Section 3（集成测试）。*
