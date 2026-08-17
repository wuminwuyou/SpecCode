<!-- SpecCode 约束层（speccode init 生成；architecture.yaml 变更后重跑 speccode teach index 重新生成薄索引） -->
@.SpecCode/.architecture/rules-thin.yaml

## SpecCode 架构约束

- 写码前遵守架构规约（rules-thin.yaml 薄索引）；跨模块依赖方向违规会被护栏拦截。
- 用 `/specguard` skill 加载约束并自检；完整规则用 `{{GUARD_QUERY}} --file <路径>` 检索。
