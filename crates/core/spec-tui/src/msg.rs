//! 消息枚举：charmed-bubbletea（Elm 架构）的模型消息 + harness 线程消息 + model → driver 命令。
//!
//! charmed 的 `Message` 是 type-erased（`Message::new(MyMsg)` + `downcast_ref`），
//! 这里定义具体类型。`SpecTuiMsg::Agent` 由 driver 线程直接发进 charmed 的 input channel。

use bubbletea::key::KeyMsg;

/// 模型收到的全部消息。
#[derive(Debug)]
pub enum SpecTuiMsg {
    /// 键盘事件（charmed 自动发）
    Key(KeyMsg),
    /// 周期 tick：spinner 动画
    Tick,
    /// harness 线程消息（driver 直接送 input channel）
    Agent(SpecAgentMsg),
}

/// harness 线程 → 模型（std mpsc，全 Send）。
#[derive(Debug)]
pub enum SpecAgentMsg {
    /// 结构化事件（教/查询/计划/拦/写/豁免/回答/完成）
    Event(spec_harness::Event),
    /// 令牌增量
    Delta(String),
    /// 豁免审批请求（model 应切 AskApproval 态弹 y/n）
    ApprovalRequest { path: String, reason: String },
    /// 最终报告（一次跑完）
    Report(Box<spec_harness::Report>),
}

/// model → driver 线程命令。
#[derive(Debug)]
pub enum UiCommand {
    /// 提交任务（driver 跑 harness）
    Prompt(String),
    /// 退出
    Quit,
}
