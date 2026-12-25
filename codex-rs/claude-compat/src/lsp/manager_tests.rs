// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The manager against a language server that is a small Python script: it answers
//! `initialize`, records the notifications it gets, and has methods of its own to show the
//! record, to answer "content modified" twice before answering, and to exit; given a number
//! of seconds as its second argument, it answers `initialize` only after them. The tests are
//! skipped where no `python3` is on the `PATH`.

use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

const SERVER: &str = r#"
import json, sys, time

def read():
    length = None
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        name, value = line.split(b":", 1)
        if name.lower() == b"content-length":
            length = int(value)
    return json.loads(sys.stdin.buffer.read(length))

def send(message):
    body = json.dumps(message).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()

seen, tries = [], 0
while True:
    message = read()
    if message is None:
        break
    if message.get("method") == "exit":
        sys.exit(0)
    method, params = message.get("method"), message.get("params") or {}
    if "id" not in message:
        document = params.get("textDocument", {})
        changes = params.get("contentChanges") or [{}]
        seen.append([method, document.get("version"), document.get("text", changes[0].get("text"))])
        if method in ("textDocument/didOpen", "textDocument/didChange"):
            text = document.get("text", changes[0].get("text"))
            send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {
                "uri": document["uri"],
                "diagnostics": [{"message": "seen " + text, "severity": 2,
                                 "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}}],
            }})
        continue
    if method == "test/exit":
        sys.exit(3)
    if method == "shutdown":
        open(sys.argv[1], "w").write("shut down")
        send({"jsonrpc": "2.0", "id": message["id"], "result": None})
        continue
    if method == "test/flaky":
        tries += 1
        if tries < 3:
            send({"jsonrpc": "2.0", "id": message["id"], "error": {"code": -32801, "message": "content modified"}})
            continue
        result = tries
    elif method == "test/seen":
        result = seen
    elif method == "test/refuse":
        send({"jsonrpc": "2.0", "id": message["id"], "error": {"code": -32603, "message": "no"}})
        continue
    else:
        if method == "initialize" and len(sys.argv) > 2:
            time.sleep(float(sys.argv[2]))
        result = {"capabilities": {}, "workspace": params.get("rootPath")}
    send({"jsonrpc": "2.0", "id": message["id"], "result": result})
"#;

fn python3() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join("python3"))
        .find(|candidate| candidate.is_file())
}

struct Fixture {
    dir: tempfile::TempDir,
    manager: Arc<LspManager>,
}

impl Fixture {
    /// A workspace with the file `a.x`, and a manager whose one server handles `.x`.
    fn new(python: &Path, max_restarts: u32) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("server.py");
        std::fs::write(&script, SERVER).expect("write server");
        std::fs::write(dir.path().join("a.x"), "one").expect("write file");
        let config = LspServerConfig {
            name: "plugin:p:fake".to_string(),
            command: python.to_string_lossy().into_owned(),
            args: vec![
                script.to_string_lossy().into_owned(),
                dir.path().join("shutdown").to_string_lossy().into_owned(),
            ],
            extension_to_language: BTreeMap::from([(".x".to_string(), "xlang".to_string())]),
            env: Vec::new(),
            initialization_options: json!({}),
            settings: Some(json!({"level": 1})),
            workspace_folder: None,
            startup_timeout: Some(Duration::from_secs(30)),
            request_timeout: Duration::from_secs(30),
            max_restarts,
            restart_on_crash: true,
            shutdown_timeout: Duration::from_secs(30),
            diagnostics: true,
        };
        let manager = Arc::new(LspManager::new(vec![config], dir.path().to_path_buf()));
        Self { dir, manager }
    }

    fn file(&self) -> PathBuf {
        self.dir.path().join("a.x")
    }

    async fn ask(&self, method: &str) -> Result<Value, RequestError> {
        self.manager.request(&self.file(), method, json!({})).await
    }
}

#[tokio::test]
async fn starts_the_server_and_keeps_its_files_as_the_disk_has_them() {
    let Some(python) = python3() else {
        return;
    };
    let fixture = Fixture::new(&python, 3);
    assert_eq!(
        fixture.ask("test/seen").await,
        Ok(json!([
            ["initialized", null, null],
            ["workspace/didChangeConfiguration", null, null],
            ["textDocument/didOpen", 1, "one"],
        ]))
    );

    // Unchanged, the file is not sent again; changed, it is, and saved.
    assert_eq!(
        fixture
            .ask("test/seen")
            .await
            .map(|seen| seen.as_array().map(Vec::len)),
        Ok(Some(3))
    );
    std::fs::write(fixture.file(), "two, longer").expect("rewrite");
    let seen = fixture.ask("test/seen").await.expect("answered");
    assert_eq!(
        seen.as_array().map(|seen| seen[3..].to_vec()),
        Some(vec![
            json!(["textDocument/didChange", 2, "two, longer"]),
            json!(["textDocument/didSave", null, null]),
        ])
    );

    // A file that is gone is closed; asking about it then fails without ending the server.
    std::fs::remove_file(fixture.file()).expect("remove");
    assert!(matches!(
        fixture.ask("test/seen").await,
        Err(RequestError::Request(message)) if message.starts_with("Failed to sync file open")
    ));
    std::fs::write(fixture.file(), "three").expect("recreate");
    let seen = fixture.ask("test/seen").await.expect("answered");
    assert_eq!(
        seen.as_array().map(|seen| seen[5..].to_vec()),
        Some(vec![
            json!(["textDocument/didClose", null, null]),
            json!(["textDocument/didOpen", 1, "three"]),
        ])
    );
}

#[tokio::test]
async fn asks_again_while_the_content_is_modified_and_reports_other_errors() {
    let Some(python) = python3() else {
        return;
    };
    let fixture = Fixture::new(&python, 3);
    assert_eq!(fixture.ask("test/flaky").await, Ok(json!(3)));
    assert_eq!(
        fixture.ask("test/refuse").await,
        Err(RequestError::Request(
            "LSP request 'test/refuse' failed for server 'plugin:p:fake': no".to_string()
        ))
    );
}

#[tokio::test]
async fn a_server_that_ended_is_started_again_up_to_its_limit() {
    let Some(python) = python3() else {
        return;
    };
    let fixture = Fixture::new(&python, 1);
    assert!(matches!(
        fixture.ask("test/exit").await,
        Err(RequestError::Request(_))
    ));
    // Started again: the new server has seen only its own start.
    assert_eq!(
        fixture
            .ask("test/seen")
            .await
            .map(|seen| seen.as_array().map(Vec::len)),
        Ok(Some(3))
    );
    // A start that went well forgets the crashes before it.
    assert!(fixture.ask("test/exit").await.is_err());
    assert!(fixture.ask("test/seen").await.is_ok());

    let fixture = Fixture::new(&python, 0);
    assert!(fixture.ask("test/exit").await.is_err());
    assert_eq!(
        fixture.ask("test/seen").await,
        Err(RequestError::Start(
            "LSP server 'plugin:p:fake' exceeded max crash recovery attempts (0)".to_string()
        ))
    );
}

#[tokio::test]
async fn files_without_a_server_and_servers_that_are_not_installed() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("a.x"), "").expect("write file");
    let config = LspServerConfig {
        name: "plugin:p:missing".to_string(),
        command: "ccn-test-no-such-language-server".to_string(),
        args: Vec::new(),
        extension_to_language: BTreeMap::from([(".x".to_string(), "xlang".to_string())]),
        env: Vec::new(),
        initialization_options: json!({}),
        settings: None,
        workspace_folder: None,
        startup_timeout: None,
        request_timeout: Duration::from_secs(1),
        max_restarts: 3,
        restart_on_crash: true,
        shutdown_timeout: Duration::from_secs(1),
        diagnostics: true,
    };
    let manager = LspManager::new(vec![config], dir.path().to_path_buf());
    assert_eq!(
        manager
            .request(&dir.path().join("notes.md"), "m", json!({}))
            .await,
        Err(RequestError::NoServer)
    );
    assert_eq!(
        manager
            .request(&dir.path().join("a.x"), "m", json!({}))
            .await,
        Err(RequestError::Start(
            "Executable not found in $PATH: \"ccn-test-no-such-language-server\"".to_string()
        ))
    );
}

#[tokio::test]
async fn an_edited_file_is_sent_and_what_the_server_reports_is_kept() {
    let Some(python) = python3() else {
        return;
    };
    let fixture = Fixture::new(&python, 3);
    assert_eq!(fixture.manager.take_diagnostics(), None);
    // The edit starts the server; a file no server handles is passed over.
    fixture
        .manager
        .file_edited(&fixture.dir.path().join("notes.md"))
        .await;
    fixture.manager.file_edited(&fixture.file()).await;
    let seen = fixture.ask("test/seen").await.expect("answered");
    assert_eq!(
        seen.as_array().map(|seen| seen[2..].to_vec()),
        Some(vec![
            json!(["textDocument/didOpen", 1, "one"]),
            json!(["textDocument/didSave", null, null]),
        ])
    );
    // The answer came after the report, on the same stream.
    assert_eq!(
        fixture
            .manager
            .take_diagnostics()
            .map(|report| report.summary)
            .as_deref(),
        Some("a.x:\n  ⚠ [Line 1:1] seen one")
    );
    assert_eq!(fixture.manager.take_diagnostics(), None);

    std::fs::write(fixture.file(), "two, longer").expect("rewrite");
    fixture.manager.file_edited(&fixture.file()).await;
    fixture.ask("test/seen").await.expect("answered");
    assert_eq!(
        fixture
            .manager
            .take_diagnostics()
            .map(|report| report.summary)
            .as_deref(),
        Some("a.x:\n  ⚠ [Line 1:1] seen two, longer")
    );
}

#[tokio::test]
async fn a_crashed_server_stays_down_without_restart_on_crash_and_shutdown_asks_first() {
    let Some(python) = python3() else {
        return;
    };
    let mut fixture = Fixture::new(&python, 3);
    Arc::get_mut(&mut fixture.manager)
        .expect("only holder")
        .servers[0]
        .config
        .restart_on_crash = false;
    assert!(fixture.ask("test/exit").await.is_err());
    assert_eq!(
        fixture.ask("test/seen").await,
        Err(RequestError::Start(
            "LSP server 'plugin:p:fake' crashed and is not restarted (restartOnCrash is false)"
                .to_string()
        ))
    );

    let fixture = Fixture::new(&python, 3);
    assert!(fixture.ask("test/seen").await.is_ok());
    fixture.manager.shutdown().await;
    assert_eq!(
        std::fs::read_to_string(fixture.dir.path().join("shutdown"))
            .ok()
            .as_deref(),
        Some("shut down")
    );
    // Shut down, a server is started again by the next call.
    assert!(fixture.ask("test/seen").await.is_ok());
}

#[tokio::test]
async fn a_server_slow_to_start_is_left_starting_while_calls_give_up_on_it() {
    let Some(python) = python3() else {
        return;
    };
    let mut fixture = Fixture::new(&python, 3);
    let config = &mut Arc::get_mut(&mut fixture.manager)
        .expect("only holder")
        .servers[0]
        .config;
    config.args.push("3".to_string());
    config.startup_timeout = None;
    config.request_timeout = Duration::from_secs(1);

    // The first call waits as long as a request may take.
    let still_starting: Result<Value, RequestError> = Err(RequestError::Start(
        "LSP server 'plugin:p:fake' is still starting".to_string(),
    ));
    assert_eq!(fixture.ask("test/seen").await, still_starting);
    // The next one does not wait again.
    let asked = std::time::Instant::now();
    assert_eq!(fixture.ask("test/seen").await, still_starting);
    assert!(asked.elapsed() < Duration::from_millis(900));

    // The server was left starting, and answers once it has started: it saw one start only.
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        match fixture.ask("test/seen").await {
            Ok(seen) => {
                assert_eq!(seen.as_array().map(Vec::len), Some(3));
                break;
            }
            Err(err) => assert!(
                std::time::Instant::now() < deadline,
                "the server never started: {err:?}"
            ),
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test]
async fn shutting_down_ends_a_server_that_is_still_starting() {
    let Some(python) = python3() else {
        return;
    };
    let mut fixture = Fixture::new(&python, 3);
    let config = &mut Arc::get_mut(&mut fixture.manager)
        .expect("only holder")
        .servers[0]
        .config;
    config.args.push("600".to_string());
    config.startup_timeout = None;
    config.request_timeout = Duration::from_millis(200);
    assert!(matches!(
        fixture.ask("test/seen").await,
        Err(RequestError::Start(message)) if message.ends_with("is still starting")
    ));
    fixture.manager.shutdown().await;
    assert!(
        fixture.manager.servers[0]
            .state
            .lock()
            .await
            .starting
            .is_none()
    );
}
