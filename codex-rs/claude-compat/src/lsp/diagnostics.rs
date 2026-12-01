// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! What the language servers report about files (`textDocument/publishDiagnostics`), kept
//! until the model is told, as Claude Code keeps it: a diagnostic the model was already
//! told about a file is not told again until the file is edited, at most
//! [`MAX_PER_FILE`] are told about a file and [`MAX_TOTAL`] at a time, the most severe
//! first.

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Mutex;

use serde_json::Value;
use serde_json::json;

use crate::tools::lsp::uri_path;

const MAX_PER_FILE: usize = 10;
const MAX_TOTAL: usize = 30;
/// For how many files what was told is remembered; the file told about longest ago is
/// forgotten first.
const MAX_DELIVERED_FILES: usize = 500;
const MAX_SUMMARY_CHARS: usize = 4000;
const TRUNCATION_MARKER: &str = "…[truncated]";

#[derive(Clone, Debug)]
struct Diagnostic {
    message: String,
    /// 1 (error) to 4 (hint), as the protocol numbers them.
    severity: u64,
    line: u64,
    character: u64,
    code: Option<String>,
    source: Option<String>,
    /// What tells this diagnostic from another of the same file.
    key: String,
}

#[derive(Default)]
struct State {
    /// The reports not yet told, in the order they came, each a file's path and what was
    /// reported about it.
    pending: Vec<(String, Vec<Diagnostic>)>,
    /// What was told about each file, with the moment it was last added to.
    delivered: HashMap<String, (HashSet<String>, u64)>,
    clock: u64,
}

#[derive(Default)]
pub struct Diagnostics(Mutex<State>);

/// The diagnostics told to the model at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticsReport {
    /// Claude Code's summary of them, file by file.
    pub summary: String,
    /// How many diagnostics it lists.
    pub issues: usize,
    /// In how many files.
    pub files: usize,
}

impl Diagnostics {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Takes in the parameters of a `textDocument/publishDiagnostics` notification. A
    /// report of no diagnostics is dropped.
    pub fn publish(&self, params: &Value) {
        let (Some(uri), Some(reported)) = (
            params.get("uri").and_then(Value::as_str),
            params.get("diagnostics").and_then(Value::as_array),
        ) else {
            return;
        };
        let diagnostics: Vec<Diagnostic> = reported.iter().map(diagnostic).collect();
        if !diagnostics.is_empty() {
            self.state().pending.push((uri_path(uri), diagnostics));
        }
    }

    /// Forgets what was told about the file `path`, which was edited: what a server still
    /// reports about it is told again.
    pub fn file_edited(&self, path: &str) {
        self.state().delivered.remove(path);
    }

    /// The diagnostics not yet told, as Claude Code's summary of them, and marks them told;
    /// `None` when there is nothing new.
    pub fn take_report(&self) -> Option<DiagnosticsReport> {
        let mut state = self.state();
        let pending = std::mem::take(&mut state.pending);
        let mut files: Vec<(String, Vec<Diagnostic>)> = Vec::new();
        for (path, diagnostics) in pending {
            let index = match files.iter().position(|(file, _)| *file == path) {
                Some(index) => index,
                None => {
                    files.push((path.clone(), Vec::new()));
                    files.len() - 1
                }
            };
            for diagnostic in diagnostics {
                let told = state
                    .delivered
                    .get(&path)
                    .is_some_and(|(keys, _)| keys.contains(&diagnostic.key));
                let listed = files[index]
                    .1
                    .iter()
                    .any(|other| other.key == diagnostic.key);
                if !told && !listed {
                    files[index].1.push(diagnostic);
                }
            }
        }
        let mut total = 0;
        for (_, diagnostics) in &mut files {
            diagnostics.sort_by_key(|diagnostic| diagnostic.severity);
            diagnostics.truncate(MAX_PER_FILE.min(MAX_TOTAL - total));
            total += diagnostics.len();
        }
        files.retain(|(_, diagnostics)| !diagnostics.is_empty());
        if files.is_empty() {
            return None;
        }
        for (path, diagnostics) in &files {
            state.clock += 1;
            let now = state.clock;
            let (keys, used) = state.delivered.entry(path.clone()).or_default();
            keys.extend(diagnostics.iter().map(|diagnostic| diagnostic.key.clone()));
            *used = now;
        }
        while state.delivered.len() > MAX_DELIVERED_FILES {
            let Some(oldest) = state
                .delivered
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                .map(|(path, _)| path.clone())
            else {
                break;
            };
            state.delivered.remove(&oldest);
        }
        Some(DiagnosticsReport {
            summary: summary(&files),
            issues: files.iter().map(|(_, diagnostics)| diagnostics.len()).sum(),
            files: files.len(),
        })
    }
}

fn diagnostic(reported: &Value) -> Diagnostic {
    let message = reported
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    // A diagnostic without a severity counts as an error, as in Claude Code.
    let severity = reported
        .get("severity")
        .and_then(Value::as_u64)
        .filter(|severity| (1..=4).contains(severity))
        .unwrap_or(1);
    let position = |name: &str| {
        reported
            .get("range")
            .and_then(|range| range.get("start"))
            .and_then(|start| start.get(name))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    let code = match reported.get("code") {
        Some(Value::String(code)) => Some(code.clone()),
        Some(Value::Number(code)) => Some(code.to_string()),
        _ => None,
    }
    .filter(|code| !code.is_empty());
    let source = reported
        .get("source")
        .and_then(Value::as_str)
        .filter(|source| !source.is_empty())
        .map(str::to_string);
    let key = json!([message, severity, reported.get("range"), source, code]).to_string();
    Diagnostic {
        message,
        severity,
        line: position("line"),
        character: position("character"),
        code,
        source,
        key,
    }
}

/// Claude Code's text for diagnostics: each file by its name, then a line for each
/// diagnostic, cut at [`MAX_SUMMARY_CHARS`] characters.
fn summary(files: &[(String, Vec<Diagnostic>)]) -> String {
    let text = files
        .iter()
        .map(|(path, diagnostics)| {
            let name = path
                .rsplit('/')
                .next()
                .filter(|name| !name.is_empty())
                .unwrap_or(path);
            let lines = diagnostics
                .iter()
                .map(|diagnostic| {
                    let symbol = match diagnostic.severity {
                        1 => "✘",
                        2 => "⚠",
                        3 => "ℹ",
                        _ => "★",
                    };
                    let mut line = format!(
                        "  {symbol} [Line {}:{}] {}",
                        diagnostic.line + 1,
                        diagnostic.character + 1,
                        diagnostic.message
                    );
                    if let Some(code) = &diagnostic.code {
                        line.push_str(&format!(" [{code}]"));
                    }
                    if let Some(source) = &diagnostic.source {
                        line.push_str(&format!(" ({source})"));
                    }
                    line
                })
                .collect::<Vec<_>>()
                .join("\n");
            format!("{name}:\n{lines}")
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    if text.chars().count() <= MAX_SUMMARY_CHARS {
        return text;
    }
    let kept = MAX_SUMMARY_CHARS - TRUNCATION_MARKER.chars().count();
    let mut cut: String = text.chars().take(kept).collect();
    cut.push_str(TRUNCATION_MARKER);
    cut
}

#[cfg(test)]
#[path = "diagnostics_tests.rs"]
mod tests;
