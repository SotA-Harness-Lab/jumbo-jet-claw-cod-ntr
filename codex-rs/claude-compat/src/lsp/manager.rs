// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The language servers of a workspace: which one handles a file, starting it when it is
//! first needed, keeping its view of the files it was shown equal to the disk, and asking
//! it.
//!
//! A server takes the content of a file it was sent (`textDocument/didOpen`) for the truth
//! until it is told otherwise. Nothing tells this module when a file is edited, so before
//! every request each file the server was sent is compared with the disk and sent again when
//! it changed (`didChange`, `didSave`), or closed when it is gone.

use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use std::time::SystemTime;

use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncBufReadExt;
use tokio::io::BufReader;
use tokio::process::Child;
use tokio::process::Command;

use super::client::Connection;
use super::client::NotificationHandler;
use super::client::RpcError;
use super::config::LspServerConfig;
use super::diagnostics::Diagnostics;
use super::diagnostics::DiagnosticsReport;

/// The largest file sent to a server (Claude Code's limit).
pub const MAX_FILE_BYTES: u64 = 10_000_000;
/// The server's state changed while it worked on the request (rust-analyzer while it
/// indexes): asked again, it usually answers.
const CONTENT_MODIFIED: i64 = -32801;
const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_millis(500),
    Duration::from_millis(1000),
    Duration::from_millis(2000),
];

/// Why a request has no result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestError {
    /// No server is declared for the file's extension.
    NoServer,
    /// The file is larger than [`MAX_FILE_BYTES`]; its size in bytes.
    TooLarge(u64),
    /// The server could not be started.
    Start(String),
    /// The server was running and the request failed.
    Request(String),
}

pub struct LspManager {
    servers: Vec<Server>,
    workspace: PathBuf,
    diagnostics: Arc<Diagnostics>,
}

struct Server {
    config: LspServerConfig,
    state: tokio::sync::Mutex<State>,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    /// The server while it starts.
    starting: Option<Starting>,
    /// Crashes since the server last started well.
    crashes: u32,
    /// Whether the server once ended on its own; with `restartOnCrash` false it is then not
    /// started again.
    crashed: bool,
}

/// A server being started, in a task of its own: a call that gives up waiting for it leaves
/// it starting.
struct Starting {
    task: tokio::task::JoinHandle<Result<Running, String>>,
    /// Whether a call already waited for the server as long as a request may take; the calls
    /// after it fail at once until the server has started.
    overdue: bool,
}

impl Drop for Starting {
    fn drop(&mut self) {
        // Ends the process too, which is killed when dropped.
        self.task.abort();
    }
}

struct Running {
    connection: Connection,
    /// Killed when dropped.
    _child: Child,
    /// The files the server was sent, by URI.
    open: HashMap<String, OpenFile>,
}

struct OpenFile {
    path: PathBuf,
    version: i64,
    stamp: Stamp,
}

/// A file's modification time and size, by which a change is noticed.
type Stamp = (Option<SystemTime>, u64);

impl LspManager {
    /// The servers `configs` for the workspace `workspace`; none is started yet.
    pub fn new(configs: Vec<LspServerConfig>, workspace: PathBuf) -> Self {
        Self {
            servers: configs
                .into_iter()
                .map(|config| Server {
                    config,
                    state: tokio::sync::Mutex::default(),
                })
                .collect(),
            workspace,
            diagnostics: Arc::default(),
        }
    }

    /// The first server declared for the extension of `path`, as Claude Code picks it.
    fn server_for(&self, path: &Path) -> Option<&Server> {
        let extension = format!(".{}", path.extension()?.to_string_lossy().to_lowercase());
        self.servers
            .iter()
            .find(|server| server.config.extension_to_language.contains_key(&extension))
    }

    /// Asks the server of the file `path` (absolute, on this machine). The server is started
    /// if it is not running and sent the file if it does not have it as it now is.
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "starting a server, sending it the files and asking it happen in that order, \
                  one call at a time for each server"
    )]
    pub async fn request(
        &self,
        path: &Path,
        method: &str,
        params: Value,
    ) -> Result<Value, RequestError> {
        let server = self.server_for(path).ok_or(RequestError::NoServer)?;
        let name = &server.config.name;
        let mut state = server.state.lock().await;
        let running = server
            .ensure_running(&mut state, &self.workspace, &self.diagnostics)
            .await?;
        running.sync_open_files().await;
        running.open(path, &server.config).await?;

        let mut failure = None;
        for delay in std::iter::once(None).chain(RETRY_DELAYS.into_iter().map(Some)) {
            if let Some(delay) = delay {
                tokio::time::sleep(delay).await;
            }
            match running
                .connection
                .request(method, params.clone(), Some(server.config.request_timeout))
                .await
            {
                Ok(result) => return Ok(result),
                Err(err) => {
                    let retry = err.code == Some(CONTENT_MODIFIED);
                    failure = Some(err);
                    if !retry {
                        break;
                    }
                }
            }
        }
        let message = failure.map(|err| err.message).unwrap_or_default();
        Err(RequestError::Request(format!(
            "LSP request '{method}' failed for server '{name}': {message}"
        )))
    }
}

impl LspManager {
    /// Tells the server of the file `path` that the file was edited, so that it reports on
    /// it: the server is started if it is not running, and sent the file as it now is. Does
    /// nothing for a file no server handles, or whose server's settings turn diagnostics off.
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "starting a server and sending it the files happen in that order, one call \
                  at a time for each server"
    )]
    pub async fn file_edited(&self, path: &Path) {
        let Some(server) = self.server_for(path) else {
            return;
        };
        if !server.config.diagnostics {
            return;
        }
        self.diagnostics.file_edited(&path.to_string_lossy());
        let mut state = server.state.lock().await;
        let Ok(running) = server
            .ensure_running(&mut state, &self.workspace, &self.diagnostics)
            .await
        else {
            return;
        };
        running.sync_open_files().await;
        let uri = file_uri(path);
        if !running.open.contains_key(&uri) && running.open(path, &server.config).await.is_ok() {
            // Some servers report on a file only once it is saved.
            let _ = running
                .connection
                .notify(
                    "textDocument/didSave",
                    json!({"textDocument": {"uri": uri}}),
                )
                .await;
        }
    }

    /// What the servers reported that the model was not told yet, as Claude Code's summary;
    /// `None` when there is nothing new.
    pub fn take_diagnostics(&self) -> Option<DiagnosticsReport> {
        self.diagnostics.take_report()
    }
}

impl LspManager {
    /// Shuts the running servers down, as Claude Code does when it exits: each is asked to
    /// (`shutdown`, then `exit`) and given its `shutdownTimeout` to answer, and is then
    /// ended, as is one still starting. A server not running is left as it is.
    pub async fn shutdown(self: &Arc<Self>) {
        // All at once, as Claude Code shuts its servers down.
        let mut stopping = tokio::task::JoinSet::new();
        for index in 0..self.servers.len() {
            let manager = Arc::clone(self);
            stopping.spawn(async move { manager.servers[index].shut_down().await });
        }
        while stopping.join_next().await.is_some() {}
    }
}

impl Server {
    #[expect(
        clippy::await_holding_invalid_type,
        reason = "a server's state is held while it is shut down, so that no call starts it \
                  again meanwhile"
    )]
    async fn shut_down(&self) {
        let mut state = self.state.lock().await;
        state.starting = None;
        let Some(running) = state.running.take() else {
            return;
        };
        if running.connection.is_open() {
            let _ = running
                .connection
                .request("shutdown", Value::Null, Some(self.config.shutdown_timeout))
                .await;
            let _ = running.connection.notify("exit", Value::Null).await;
        }
        // Dropping it kills the process if it is still there.
        drop(running);
    }
}

impl Server {
    /// The running server, started first when it is not running. With a `startupTimeout` the
    /// call waits for the start, which ends at that limit. Without one the server may take
    /// as long as it needs, as in Claude Code: the call waits for it as long as a request may
    /// take (`requestTimeout`), and the calls after it fail at once while it still starts.
    async fn ensure_running<'a>(
        &self,
        state: &'a mut State,
        workspace: &Path,
        diagnostics: &Arc<Diagnostics>,
    ) -> Result<&'a mut Running, RequestError> {
        let name = &self.config.name;
        if state
            .running
            .as_ref()
            .is_some_and(|running| !running.connection.is_open())
        {
            state.running = None;
            state.crashes += 1;
            state.crashed = true;
        }
        if state.running.is_none() {
            if state.crashed && !self.config.restart_on_crash {
                return Err(RequestError::Start(format!(
                    "LSP server '{name}' crashed and is not restarted (restartOnCrash is false)"
                )));
            }
            if state.crashes > self.config.max_restarts {
                return Err(RequestError::Start(format!(
                    "LSP server '{name}' exceeded max crash recovery attempts ({})",
                    self.config.max_restarts
                )));
            }
            if state.starting.is_none() {
                let config = self.config.clone();
                let workspace = workspace.to_path_buf();
                let diagnostics = Arc::clone(diagnostics);
                state.starting = Some(Starting {
                    task: tokio::spawn(
                        async move { start(&config, &workspace, &diagnostics).await },
                    ),
                    overdue: false,
                });
            }
            let Some(starting) = state.starting.as_mut() else {
                return Err(RequestError::Start(format!(
                    "LSP server '{name}' is not running"
                )));
            };
            let started = if self.config.startup_timeout.is_some() {
                Some((&mut starting.task).await)
            } else if starting.overdue {
                if starting.task.is_finished() {
                    Some((&mut starting.task).await)
                } else {
                    None
                }
            } else {
                tokio::time::timeout(self.config.request_timeout, &mut starting.task)
                    .await
                    .ok()
            };
            let Some(started) = started else {
                starting.overdue = true;
                return Err(RequestError::Start(format!(
                    "LSP server '{name}' is still starting"
                )));
            };
            state.starting = None;
            match started {
                Ok(Ok(running)) => {
                    state.crashes = 0;
                    state.running = Some(running);
                }
                Ok(Err(message)) => {
                    state.crashes += 1;
                    return Err(RequestError::Start(message));
                }
                Err(err) => {
                    state.crashes += 1;
                    return Err(RequestError::Start(format!(
                        "LSP server {name} failed to start: {err}"
                    )));
                }
            }
        }
        state
            .running
            .as_mut()
            .ok_or_else(|| RequestError::Start(format!("LSP server '{name}' is not running")))
    }
}

/// Starts and initializes a server; `Err` is the message for the model.
async fn start(
    config: &LspServerConfig,
    workspace: &Path,
    diagnostics: &Arc<Diagnostics>,
) -> Result<Running, String> {
    let name = &config.name;
    let folder = config
        .workspace_folder
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace.to_path_buf());
    let mut command = Command::new(&config.command);
    command
        .args(&config.args)
        .envs(config.env.iter().map(|(key, value)| (key, value)))
        .env("CLAUDE_PROJECT_DIR", workspace)
        .current_dir(&folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // The server leads a group of its own, killed with what it started whenever this process
    // dies, a SIGKILL included; when this process ends normally, `shutdown` stops it first.
    #[cfg(unix)]
    command.process_group(0);
    let start_error = |err: std::io::Error| {
        if err.kind() == std::io::ErrorKind::NotFound {
            format!("Executable not found in $PATH: \"{}\"", config.command)
        } else {
            format!("LSP server {name} failed to start: {err}")
        }
    };
    codex_utils_lifeline::prepare().map_err(start_error)?;
    let mut child = command.spawn().map_err(start_error)?;
    if let Some(pid) = child.id() {
        codex_utils_lifeline::adopt_or_kill(pid).map_err(start_error)?;
    }
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(format!("LSP server {name} process stdio not available"));
    };
    if let Some(stderr) = child.stderr.take() {
        let name = name.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                tracing::debug!("[LSP SERVER {name}] {line}");
            }
        });
    }
    let on_notification = config.diagnostics.then(|| {
        let diagnostics = Arc::clone(diagnostics);
        Arc::new(move |method: &str, params: &Value| {
            if method == "textDocument/publishDiagnostics" {
                diagnostics.publish(params);
            }
        }) as NotificationHandler
    });
    let connection = Connection::new(stdout, stdin, on_notification);
    let uri = file_uri(&folder);
    let params = json!({
        "processId": std::process::id(),
        "initializationOptions": config.initialization_options,
        "workspaceFolders": [{
            "uri": uri,
            "name": folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
        }],
        "rootPath": folder.to_string_lossy(),
        "rootUri": uri,
        "capabilities": {
            "workspace": {"configuration": false, "workspaceFolders": false},
            "textDocument": {
                "synchronization": {
                    "dynamicRegistration": false,
                    "willSave": false,
                    "willSaveWaitUntil": false,
                    "didSave": true,
                },
                "publishDiagnostics": {
                    "relatedInformation": true,
                    "tagSupport": {"valueSet": [1, 2]},
                    "versionSupport": false,
                    "codeDescriptionSupport": true,
                    "dataSupport": false,
                },
                "hover": {"dynamicRegistration": false, "contentFormat": ["markdown", "plaintext"]},
                "definition": {"dynamicRegistration": false, "linkSupport": true},
                "implementation": {"dynamicRegistration": false, "linkSupport": true},
                "references": {"dynamicRegistration": false},
                "documentSymbol": {
                    "dynamicRegistration": false,
                    "hierarchicalDocumentSymbolSupport": true,
                },
                "callHierarchy": {"dynamicRegistration": false},
            },
            "general": {"positionEncodings": ["utf-16"]},
        },
    });
    let describe = |err: RpcError| match config.startup_timeout {
        Some(timeout) if err.code.is_none() && err.message.starts_with("no answer") => format!(
            "LSP server '{name}' timed out after {}ms during initialization",
            timeout.as_millis()
        ),
        _ => format!("LSP server {name} initialize failed: {err}"),
    };
    connection
        .request("initialize", params, config.startup_timeout)
        .await
        .map_err(describe)?;
    connection
        .notify("initialized", json!({}))
        .await
        .map_err(|err| format!("LSP server {name} initialize failed: {err}"))?;
    if let Some(settings) = &config.settings {
        let _ = connection
            .notify(
                "workspace/didChangeConfiguration",
                json!({"settings": settings}),
            )
            .await;
    }
    Ok(Running {
        connection,
        _child: child,
        open: HashMap::new(),
    })
}

impl Running {
    /// Sends the server every file it has that changed on disk, and closes those now gone.
    async fn sync_open_files(&mut self) {
        let mut gone = Vec::new();
        for (uri, file) in &mut self.open {
            let Some(stamp) = stamp(&file.path).await else {
                gone.push(uri.clone());
                continue;
            };
            if stamp == file.stamp {
                continue;
            }
            let Ok(bytes) = tokio::fs::read(&file.path).await else {
                gone.push(uri.clone());
                continue;
            };
            file.version += 1;
            file.stamp = stamp;
            let _ = self
                .connection
                .notify(
                    "textDocument/didChange",
                    json!({
                        "textDocument": {"uri": uri, "version": file.version},
                        "contentChanges": [{"text": String::from_utf8_lossy(&bytes)}],
                    }),
                )
                .await;
            let _ = self
                .connection
                .notify(
                    "textDocument/didSave",
                    json!({"textDocument": {"uri": uri}}),
                )
                .await;
        }
        for uri in gone {
            self.open.remove(&uri);
            let _ = self
                .connection
                .notify(
                    "textDocument/didClose",
                    json!({"textDocument": {"uri": uri}}),
                )
                .await;
        }
    }

    /// Sends the server the file `path` unless it has it.
    async fn open(&mut self, path: &Path, config: &LspServerConfig) -> Result<(), RequestError> {
        let uri = file_uri(path);
        if self.open.contains_key(&uri) {
            return Ok(());
        }
        let unreadable = |err: std::io::Error| {
            RequestError::Request(format!(
                "Failed to sync file open {}: {err}",
                path.display()
            ))
        };
        let metadata = tokio::fs::metadata(path).await.map_err(unreadable)?;
        if metadata.len() > MAX_FILE_BYTES {
            return Err(RequestError::TooLarge(metadata.len()));
        }
        let bytes = tokio::fs::read(path).await.map_err(unreadable)?;
        let extension = path
            .extension()
            .map(|extension| format!(".{}", extension.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        let language = config
            .extension_to_language
            .get(&extension)
            .map_or("plaintext", String::as_str);
        self.connection
            .notify(
                "textDocument/didOpen",
                json!({"textDocument": {
                    "uri": uri,
                    "languageId": language,
                    "version": 1,
                    "text": String::from_utf8_lossy(&bytes),
                }}),
            )
            .await
            .map_err(|err| {
                RequestError::Request(format!(
                    "Failed to sync file open {}: {err}",
                    path.display()
                ))
            })?;
        self.open.insert(
            uri,
            OpenFile {
                path: path.to_path_buf(),
                version: 1,
                stamp: (metadata.modified().ok(), metadata.len()),
            },
        );
        Ok(())
    }
}

async fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = tokio::fs::metadata(path).await.ok()?;
    metadata
        .is_file()
        .then(|| (metadata.modified().ok(), metadata.len()))
}

/// The `file://` URI of an absolute path.
pub(crate) fn file_uri(path: &Path) -> String {
    url::Url::from_file_path(path)
        .map(String::from)
        .unwrap_or_else(|()| format!("file://{}", path.display()))
}

#[cfg(test)]
#[path = "manager_tests.rs"]
mod tests;
