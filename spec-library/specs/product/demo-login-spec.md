---
type: spec
name: 登录功能规约
version: 1.0.0
---

## Purpose

用户登录认证能力的行为规约——覆盖登录、会话与密码找回。

## 需求

### Requirement: 用户登录
系统 MUST 支持邮箱+密码登录认证。
#### Scenario: 成功登录
- **WHEN** 用户输入正确邮箱密码
- **THEN** 系统建立会话并进入主页
#### Scenario: 失败登录
- **WHEN** 密码错误
- **THEN** 系统返回错误提示，不建立会话

### Requirement: 密码找回
系统 SHOULD 支持邮箱验证码找回密码。
#### Scenario: 找回成功
- **WHEN** 用户申请找回并输入正确验证码
- **THEN** 系统允许重设密码

### Requirement: 会话超时
会话 MUST 在 30 分钟无操作后失效。
