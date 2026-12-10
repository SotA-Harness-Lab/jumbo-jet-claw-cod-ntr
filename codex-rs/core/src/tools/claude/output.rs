// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The result of a Claude tool: Claude Code's text for the model and Claude Code's
//! `tool_response` for hooks.

use codex_code_mode::CodeModeToolResult;
use codex_protocol::models::FunctionCallOutputBody;
use codex_protocol::models::FunctionCallOutputContentItem;
use codex_protocol::models::FunctionCallOutputPayload;
use codex_protocol::models::ResponseInputItem;
use codex_utils_path_uri::PathUri;
use serde_json::Value;

use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;

/// Tokens the history's limit for a skill's text lies above the text's estimate, so that the
/// estimate being low cuts nothing.
const SKILL_TOKEN_MARGIN: usize = 1_000;

pub(crate) struct ClaudeToolOutput {
    text: String,
    is_error: bool,
    tool_response: Value,
    external_context: bool,
    /// Text and images in place of `text`, for a result with images (a PDF's pages, a
    /// notebook's plots); `text` is then what logs and code mode see.
    content: Option<Vec<FunctionCallOutputContentItem>>,
    /// The modification time and size of a file `Read` showed only some lines of.
    partial_read: Option<(i64, u64)>,
    /// The directory the tool worked in, for its `PostToolUse` hooks, when that is not the
    /// environment's own.
    hook_cwd: Option<PathUri>,
    /// What a code mode script receives in place of `text`.
    code_mode_result: Option<Value>,
    /// The token limit the history holds `text` to, for a tool that has cut its output to a
    /// limit of its own.
    history_token_limit: Option<usize>,
    /// The skill whose text this result is.
    invoked_skill: Option<String>,
}

impl ClaudeToolOutput {
    pub(crate) fn new(text: String, tool_response: Value) -> Self {
        Self {
            text,
            is_error: false,
            tool_response,
            external_context: false,
            content: None,
            partial_read: None,
            hook_cwd: None,
            code_mode_result: None,
            history_token_limit: None,
            invoked_skill: None,
        }
    }

    /// A result whose content items (text and images) are what the model receives.
    pub(crate) fn with_content(
        text: String,
        content: Vec<FunctionCallOutputContentItem>,
        tool_response: Value,
    ) -> Self {
        Self {
            content: Some(content),
            ..Self::new(text, tool_response)
        }
    }

    /// A result Claude Code marks as an error, such as a command that exited with a
    /// non-zero code: the model sees `text`, `PostToolUseFailure` hooks run with it.
    pub(crate) fn error(text: String, tool_response: Value) -> Self {
        Self {
            is_error: true,
            ..Self::new(text, tool_response)
        }
    }

    /// Gives the tool's `PostToolUse` hooks `cwd` as the directory the tool worked in, as
    /// its `PreToolUse` hooks have it.
    pub(crate) fn with_hook_cwd(mut self, cwd: Option<PathUri>) -> Self {
        self.hook_cwd = cwd;
        self
    }

    /// Gives a code mode script `result`, when there is one, in place of the text the model
    /// reads.
    pub(crate) fn with_code_mode_result(mut self, result: Option<Value>) -> Self {
        self.code_mode_result = result;
        self
    }

    /// Holds the result in the history to `tokens`, the limit the tool cut its output to,
    /// in place of the model's own limit.
    pub(crate) fn with_history_token_limit(mut self, tokens: Option<usize>) -> Self {
        self.history_token_limit = tokens;
        self
    }

    /// Marks the result as content from outside the session (a web page, search results),
    /// as Codex's own web tools do.
    pub(crate) fn with_external_context(mut self) -> Self {
        self.external_context = true;
        self
    }

    /// Keeps with the result, in the session's history, the modification time and size of
    /// the file it shows only some lines of, so that a resumed session knows the file was
    /// read, as Claude Code knows it from its transcript.
    pub(crate) fn with_partial_read(mut self, modified_at_ms: i64, size: u64) -> Self {
        self.partial_read = Some((modified_at_ms, size));
        self
    }

    /// Marks the result as the text of the skill `name`, and has the history keep it whole:
    /// a skill is instructions the model follows, and cut to the budget of a command's
    /// output it would lose its middle. A new context window keeps a reference to the skill
    /// in its place (`crate::skill_retention`).
    pub(crate) fn with_invoked_skill(mut self, name: &str) -> Self {
        self.history_token_limit = Some(
            codex_utils_output_truncation::approx_token_count(&self.text)
                .saturating_add(SKILL_TOKEN_MARGIN),
        );
        self.invoked_skill = Some(name.to_string());
        self
    }
}

impl ToolOutput for ClaudeToolOutput {
    fn log_output(&self) -> String {
        self.text.clone()
    }

    fn success_for_logging(&self) -> bool {
        !self.is_error
    }

    fn fallback_token_limit_override(&self) -> Option<usize> {
        self.history_token_limit
    }

    fn post_tool_use_cwd(&self) -> Option<PathUri> {
        self.hook_cwd.clone()
    }

    fn to_response_item(&self, call_id: &str, _payload: &ToolPayload) -> ResponseInputItem {
        ResponseInputItem::FunctionCallOutput {
            call_id: call_id.to_string(),
            output: FunctionCallOutputPayload {
                body: match &self.content {
                    Some(content) => FunctionCallOutputBody::ContentItems(content.clone()),
                    None => FunctionCallOutputBody::Text(self.text.clone()),
                },
                success: Some(!self.is_error),
            },
        }
    }

    fn post_tool_use_response(&self, _call_id: &str, _payload: &ToolPayload) -> Option<Value> {
        Some(self.tool_response.clone())
    }

    fn contains_external_context(&self) -> bool {
        self.external_context
    }

    fn post_tool_use_failure(&self) -> Option<String> {
        self.is_error.then(|| self.text.clone())
    }

    fn code_mode_result(&self, _payload: &ToolPayload) -> CodeModeToolResult {
        CodeModeToolResult::from(
            self.code_mode_result
                .clone()
                .unwrap_or_else(|| Value::String(self.text.clone())),
        )
    }

    fn partial_read_stamp(&self) -> Option<(i64, u64)> {
        self.partial_read
    }

    fn invoked_skill(&self) -> Option<&str> {
        self.invoked_skill.as_deref()
    }
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
