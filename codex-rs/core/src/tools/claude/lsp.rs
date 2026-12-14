// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `LSP`: Claude Code's code intelligence tool, answered by the language servers that the
//! plugins installed in Claude Code declare.
//!
//! Nothing is delegated to a Codex tool, since Codex has no language servers: the servers
//! are run by `codex_claude_compat::lsp`, as child processes of this program, outside the
//! sandbox like MCP servers. What stays Codex's is the access to the file asked about: it is
//! looked up through the executor filesystem under the turn's sandbox, and Claude Code's
//! `Read` rules decide about it. The servers run on this machine, so the tool refuses a file
//! of a remote environment.
//!
//! The tool needs none of the other Claude tools, so it is offered with the Claude tool set
//! off too, beside Codex's own tools; Claude Code's permission rules are then not read, as
//! for every tool.
//!
//! As in Claude Code, the model is also told what a server reports about a file after an
//! edit of it: `Write` and `Edit` (Codex's `apply_patch` with the Claude tool set off) tell
//! the file's server of the edit, and what the servers
//! have reported since is added to the conversation after the next tool call (see
//! [`after_tool_call`]).

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::Weak;

use codex_claude_compat::lsp::LspManager;
use codex_claude_compat::lsp::LspServerConfig;
use codex_claude_compat::lsp::RequestError;
use codex_claude_compat::tools::LSP;
use codex_claude_compat::tools::lsp;
use codex_claude_compat::tools::lsp::LspInput;
use codex_claude_compat::tools::lsp::LspResult;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use serde_json::Value;
use serde_json::json;

use super::PermissionInput;
use super::ToolSwap;
use super::check_permission;
use super::failed;
use super::files::FileTarget;
use super::output::ClaudeToolOutput;
use super::parse_claude_arguments;
use super::rejected;
use crate::function_tool::FunctionCallError;
use crate::session::turn_context::TurnContext;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;

/// Offers `LSP` when a plugin in use declares a language server, as Claude Code keeps the
/// tool inactive until one is installed, with the Claude tool set on or off. It replaces no
/// Codex tool.
pub(super) fn install(swap: &mut ToolSwap<'_>, turn_context: &TurnContext) {
    let servers = declared_servers(turn_context);
    if !servers.is_empty() {
        swap.add(LspHandler { servers });
    }
}

/// The servers declared by each set of plugins, by the plugins' directories.
type DeclaredServers = HashMap<Vec<PathBuf>, Arc<Vec<LspServerConfig>>>;

/// The running managers, by workspace and by the address of the declarations they run.
type RunningManagers = HashMap<(PathBuf, usize), Weak<LspManager>>;

/// The language servers of the plugins in use, read once for each set of plugins: the
/// tools are set up for every turn, and the declarations change only with the plugins.
fn declared_servers(turn_context: &TurnContext) -> Arc<Vec<LspServerConfig>> {
    static DECLARED: LazyLock<Mutex<DeclaredServers>> = LazyLock::new(Mutex::default);
    let roots: Vec<PathBuf> = turn_context
        .config
        .claude_plugins
        .iter()
        .map(|plugin| plugin.install_path.clone())
        .collect();
    let mut declared = DECLARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(servers) = declared.get(&roots) {
        return Arc::clone(servers);
    }
    let mut servers = Vec::new();
    for root in &roots {
        let (found, warnings) =
            codex_claude_compat::lsp::plugin_lsp_servers(root, &|name| std::env::var(name).ok());
        for warning in warnings {
            tracing::warn!("{warning}");
        }
        servers.extend(found);
    }
    let servers = Arc::new(servers);
    declared.insert(roots, Arc::clone(&servers));
    servers
}

/// The servers running for a workspace, shared by the sessions working in it (a session and
/// its subagents), and ended when the last of them ends.
fn manager_for(workspace: &Path, servers: &Arc<Vec<LspServerConfig>>) -> Arc<LspManager> {
    static MANAGERS: LazyLock<Mutex<RunningManagers>> = LazyLock::new(Mutex::default);
    // The declarations are one allocation for each set of plugins (see `declared_servers`).
    let key = (workspace.to_path_buf(), Arc::as_ptr(servers) as usize);
    let mut managers = MANAGERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    managers.retain(|_, manager| manager.strong_count() > 0);
    if let Some(manager) = managers.get(&key).and_then(Weak::upgrade) {
        return manager;
    }
    let manager = Arc::new(LspManager::new(
        servers.as_ref().clone(),
        workspace.to_path_buf(),
    ));
    managers.insert(key, Arc::downgrade(&manager));
    manager
}

/// The session's hold on its workspace's servers.
struct SessionServers(Arc<LspManager>);

/// The servers of the session's working directory, held by the session from its first use
/// of them.
fn session_servers(
    invocation: &ToolInvocation,
    servers: &Arc<Vec<LspServerConfig>>,
) -> Arc<LspManager> {
    let workspace = invocation.turn.config.cwd.as_path();
    let held = invocation
        .session
        .services
        .session_extension_data
        .get_or_init::<SessionServers>(|| SessionServers(manager_for(workspace, servers)));
    Arc::clone(&held.0)
}

/// Run after every call of a Claude tool, once its `PostToolUse` hooks are done (a hook may
/// have formatted the file). `edited` holds the files the call changed (the `file_path` of
/// a `Write` or `Edit` call, the files of an `apply_patch` call): each file's server is told
/// of the edit, in the background, since a server may take long to
/// start. Then what the servers reported since the last call is added to the conversation in
/// Claude Code's words. A report usually comes after the edit's own result has gone to the
/// model, so the model is told of it after its next tool call, as Claude Code tells it with
/// the next request.
pub(super) async fn after_tool_call(invocation: &ToolInvocation, edited: &[String]) {
    let servers = declared_servers(&invocation.turn);
    if servers.is_empty() {
        return;
    }
    let manager = session_servers(invocation, &servers);
    for file_path in edited {
        let Ok(target) = FileTarget::resolve(invocation, file_path) else {
            continue;
        };
        if target.environment.environment().is_remote() {
            continue;
        }
        let path = PathBuf::from(target.native_path());
        let manager = Arc::clone(&manager);
        tokio::spawn(async move { manager.file_edited(&path).await });
    }
    if let Some(summary) = manager.take_diagnostics() {
        let text = format!(
            "<new-diagnostics>The following new diagnostic issues were detected:\n\n{summary}</new-diagnostics>"
        );
        crate::hook_runtime::record_additional_contexts(
            &invocation.session,
            &invocation.turn,
            vec![codex_hooks::HookContext::harness(text)],
        )
        .await;
    }
}

struct LspHandler {
    servers: Arc<Vec<LspServerConfig>>,
}

impl ToolExecutor<ToolInvocation> for LspHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(LSP)
    }

    fn spec(&self) -> ToolSpec {
        let integer = |description: &str| JsonSchema::integer(Some(description.to_string()));
        let string = |description: &str| JsonSchema::string(Some(description.to_string()));
        let properties = BTreeMap::from([
            (
                "operation".to_string(),
                JsonSchema::string_enum(
                    lsp::OPERATIONS
                        .iter()
                        .map(|operation| Value::String((*operation).to_string()))
                        .collect(),
                    Some(lsp::OPERATION_PARAM_DESCRIPTION.to_string()),
                ),
            ),
            (
                "filePath".to_string(),
                string(lsp::FILE_PATH_PARAM_DESCRIPTION),
            ),
            ("line".to_string(), integer(lsp::LINE_PARAM_DESCRIPTION)),
            (
                "character".to_string(),
                integer(lsp::CHARACTER_PARAM_DESCRIPTION),
            ),
            ("query".to_string(), string(lsp::QUERY_PARAM_DESCRIPTION)),
        ]);
        ToolSpec::Function(ResponsesApiTool {
            name: LSP.to_string(),
            description: lsp::DESCRIPTION.to_string(),
            strict: false,
            defer_loading: None,
            parameters: JsonSchema::object(
                properties,
                Some(
                    ["operation", "filePath", "line", "character"]
                        .map(str::to_string)
                        .to_vec(),
                ),
                Some(false.into()),
            ),
            output_schema: None,
        })
    }

    fn supports_parallel_tool_calls(&self) -> bool {
        true
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(self.handle_call(invocation))
    }
}

impl CoreToolRuntime for LspHandler {
    fn matches_kind(&self, payload: &ToolPayload) -> bool {
        matches!(payload, ToolPayload::Function { .. })
    }
}

impl LspHandler {
    async fn handle_call(
        &self,
        invocation: ToolInvocation,
    ) -> Result<Box<dyn ToolOutput>, FunctionCallError> {
        let arguments: Value = parse_claude_arguments(LSP, &invocation)?;
        let input = LspInput::parse(arguments).map_err(|message| rejected(&message))?;
        let target = FileTarget::resolve(&invocation, &input.file_path)?;
        if target.environment.environment().is_remote() {
            return Err(rejected(
                "LSP servers run on this machine and cannot be asked about a file of a remote environment.",
            ));
        }
        match target.metadata().await? {
            None => {
                return Err(rejected(&format!(
                    "File does not exist: {}",
                    input.file_path
                )));
            }
            Some(metadata) if !metadata.is_file => {
                return Err(rejected(&format!(
                    "Path is not a file: {}",
                    input.file_path
                )));
            }
            Some(_) => {}
        }
        let path = target.native_path();
        let _permission =
            check_permission(&invocation, LSP, PermissionInput::ReadPath(&path)).await?;

        let servers = session_servers(&invocation, &self.servers);
        let cwd = target.cwd_display();
        // A server may take long to start or to answer: the user's interrupt ends the wait
        // (the request is then cancelled at the server).
        tokio::select! {
            () = invocation.cancellation_token.cancelled() => {
                Err(failed("The LSP request was interrupted."))
            }
            output = answer(&servers, &input, Path::new(&path), &cwd) => {
                Ok(boxed_tool_output(output))
            }
        }
    }
}

/// Asks the file's server and formats its answer, or the reason there is none, as Claude
/// Code does.
async fn answer(
    manager: &LspManager,
    input: &LspInput,
    path: &Path,
    cwd: &str,
) -> ClaudeToolOutput {
    let uri = codex_claude_compat::lsp::file_uri(path);
    let (method, params) = input.request(&uri);
    let mut result = match manager.request(path, method, params).await {
        Ok(result) => result,
        Err(error) => return unanswered(input, error),
    };
    if let Some(calls_method) = input.calls_method() {
        // The calls are asked about the first item the position has.
        let Some(item) = result.as_array().and_then(|items| items.first()).cloned() else {
            let mut none = LspResult::message(input, lsp::NO_CALL_HIERARCHY_ITEM.to_string());
            none.tool_response["resultCount"] = json!(0);
            none.tool_response["fileCount"] = json!(0);
            return ClaudeToolOutput::new(none.text, none.tool_response);
        };
        result = match manager
            .request(path, calls_method, json!({"item": item}))
            .await
        {
            Ok(result) => result,
            Err(error) => return unanswered(input, error),
        };
    }
    let located = lsp::location_paths(&input.operation, &result);
    if !located.is_empty() {
        let ignored = codex_claude_compat::lsp::git_ignored_paths(Path::new(cwd), &located).await;
        result = lsp::without_ignored(&input.operation, result, &ignored);
    }
    let formatted = lsp::format_result(input, &result, cwd);
    ClaudeToolOutput::new(formatted.text, formatted.tool_response)
}

/// The result of a call the server did not answer. A server that cannot be started is an
/// error result, as in Claude Code (newer versions); the rest is told as a result.
fn unanswered(input: &LspInput, error: RequestError) -> ClaudeToolOutput {
    let operation = &input.operation;
    let (text, is_error) = match error {
        RequestError::NoServer => (lsp::no_server_message(&input.file_path), false),
        RequestError::TooLarge(bytes) => (lsp::too_large_message(bytes), false),
        RequestError::Start(message) => (format!("Error performing {operation}: {message}"), true),
        RequestError::Request(message) => {
            (format!("Error performing {operation}: {message}"), false)
        }
    };
    let result = LspResult::message(input, text);
    if is_error {
        ClaudeToolOutput::error(result.text, result.tool_response)
    } else {
        ClaudeToolOutput::new(result.text, result.tool_response)
    }
}
