//! MockLlmClient — 脚本化假 LLM（确定性测试的核心依赖）。
//! 让 harness 的 教/拦/写后校验/计划门禁 可脱离真实 LLM 确定性验证。
//! 因 `LlmClient::complete` 接收 `&self`，用内部可变性（Cell/RefCell）计数与记录。

use spec_llm::LlmClient;
use std::cell::{Cell, RefCell};

pub struct MockLlmClient {
    /// 按调用次数返回的脚本化响应；耗尽后返回默认 done。
    pub responses: Vec<String>,
    pub calls: Cell<usize>,
    /// 记录每次调用的 system / user（供断言教注入等）
    pub system_prompts: RefCell<Vec<String>>,
    pub user_prompts: RefCell<Vec<String>>,
}

impl MockLlmClient {
    pub fn new(responses: Vec<String>) -> Self {
        MockLlmClient {
            responses,
            calls: Cell::new(0),
            system_prompts: RefCell::new(Vec::new()),
            user_prompts: RefCell::new(Vec::new()),
        }
    }
}

impl LlmClient for MockLlmClient {
    fn complete(&self, system: &str, user: &str) -> anyhow::Result<String> {
        self.calls.set(self.calls.get() + 1);
        self.system_prompts.borrow_mut().push(system.to_string());
        self.user_prompts.borrow_mut().push(user.to_string());
        let i = self.calls.get();
        if let Some(r) = self.responses.get(i - 1) {
            Ok(r.clone())
        } else {
            Ok("{\"tool\":\"done\",\"summary\":\"测试结束\"}".to_string())
        }
    }
}
