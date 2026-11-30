// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code's `LSP` tool: description, parameters, the Language Server Protocol request
//! each operation makes and the text of its results.

use std::collections::BTreeSet;
use std::collections::HashSet;

use serde_json::Value;
use serde_json::json;

use super::LSP;
use super::input::Input;

/// The tool description, Claude Code's (newer versions, with `query`).
pub const DESCRIPTION: &str = r#"Interact with Language Server Protocol (LSP) servers to get code intelligence features.

Supported operations:
- goToDefinition: Find where a symbol is defined
- findReferences: Find all references to a symbol
- hover: Get hover information (documentation, type info) for a symbol
- documentSymbol: Get all symbols (functions, classes, variables) in a document
- workspaceSymbol: Search for symbols matching a query across the entire workspace
- goToImplementation: Find implementations of an interface or abstract method
- prepareCallHierarchy: Get call hierarchy item at a position (functions/methods)
- incomingCalls: Find all functions/methods that call the function at a position
- outgoingCalls: Find all functions/methods called by the function at a position

All operations require:
- filePath: The file to operate on
- line: The line number (1-based, as shown in editors)
- character: The character offset (1-based, as shown in editors)

The workspaceSymbol operation also takes:
- query: The symbol name or partial name to search for. Always provide it — most language servers return no results for an empty query.

Note: LSP servers must be configured for the file type. If no server is available, an error will be returned."#;

pub const OPERATION_PARAM_DESCRIPTION: &str = "The LSP operation to perform";
pub const FILE_PATH_PARAM_DESCRIPTION: &str = "The absolute or relative path to the file";
pub const LINE_PARAM_DESCRIPTION: &str = "The line number (1-based, as shown in editors)";
pub const CHARACTER_PARAM_DESCRIPTION: &str = "The character offset (1-based, as shown in editors)";
pub const QUERY_PARAM_DESCRIPTION: &str = "The symbol name or partial name to search for (workspaceSymbol only). Most language servers return no results for an empty query, so always provide it when using workspaceSymbol.";

/// The operations, by Claude Code's names.
pub const OPERATIONS: &[&str] = &[
    "goToDefinition",
    "findReferences",
    "hover",
    "documentSymbol",
    "workspaceSymbol",
    "goToImplementation",
    "prepareCallHierarchy",
    "incomingCalls",
    "outgoingCalls",
];

const NO_DEFINITION: &str = "No definition found. This may occur if the cursor is not on a symbol, or if the definition is in an external library not indexed by the LSP server.";
const NO_REFERENCES: &str = "No references found. This may occur if the symbol has no usages, or if the LSP server has not fully indexed the workspace.";
const NO_HOVER: &str = "No hover information available. This may occur if the cursor is not on a symbol, or if the LSP server has not fully indexed the file.";
const NO_DOCUMENT_SYMBOLS: &str = "No symbols found in document. This may occur if the file is empty, not supported by the LSP server, or if the server has not fully indexed the file.";
const NO_WORKSPACE_SYMBOLS: &str = "No symbols found in workspace. This may occur if the workspace is empty, or if the LSP server has not finished indexing the project.";
/// The result when the position has no call hierarchy item.
pub const NO_CALL_HIERARCHY_ITEM: &str = "No call hierarchy item found at this position";

/// An `LSP` call's input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspInput {
    pub operation: String,
    pub file_path: String,
    /// 1-based, as the model gives it.
    pub line: u64,
    /// 1-based, as the model gives it.
    pub character: u64,
    pub query: Option<String>,
}

impl LspInput {
    /// Reads the model's arguments; `Err` is Claude Code's input validation message.
    pub fn parse(arguments: Value) -> Result<Self, String> {
        let mut input = Input::new(
            LSP,
            arguments,
            &["operation", "filePath", "line", "character", "query"],
        );
        let operation = input.required_string("operation");
        let file_path = input.required_string("filePath");
        let line = input.number("line");
        let character = input.number("character");
        let query = input.string("query");
        input.finish()?;
        let issue = |issue: String| {
            format!("InputValidationError: {LSP} failed due to the following issue:\n{issue}")
        };
        if !OPERATIONS.contains(&operation.as_str()) {
            return Err(issue(format!(
                "The parameter `operation` is expected as one of {} but provided as `{operation}`",
                OPERATIONS.join(", ")
            )));
        }
        let position = |name: &str, value: Option<f64>| match value {
            None => Err(issue(format!("The required parameter `{name}` is missing"))),
            Some(value) if value >= 1.0 && value.fract() == 0.0 => Ok(value as u64),
            Some(_) => Err(issue(format!(
                "The parameter `{name}` is expected as a positive integer"
            ))),
        };
        Ok(Self {
            line: position("line", line)?,
            character: position("character", character)?,
            operation,
            file_path,
            query,
        })
    }

    /// The request the operation makes of the server for the file `uri`: its method and
    /// parameters, positions counted from 0 as the protocol counts them. `incomingCalls` and
    /// `outgoingCalls` first ask for the call hierarchy item, then for [`Self::calls_method`]
    /// with it.
    pub fn request(&self, uri: &str) -> (&'static str, Value) {
        let document = json!({"uri": uri});
        let at = json!({
            "textDocument": document,
            "position": {"line": self.line - 1, "character": self.character - 1},
        });
        match self.operation.as_str() {
            "goToDefinition" => ("textDocument/definition", at),
            "findReferences" => {
                let mut params = at;
                params["context"] = json!({"includeDeclaration": true});
                ("textDocument/references", params)
            }
            "hover" => ("textDocument/hover", at),
            "documentSymbol" => (
                "textDocument/documentSymbol",
                json!({"textDocument": document}),
            ),
            "workspaceSymbol" => (
                "workspace/symbol",
                json!({"query": self.query.as_deref().unwrap_or_default()}),
            ),
            "goToImplementation" => ("textDocument/implementation", at),
            _ => ("textDocument/prepareCallHierarchy", at),
        }
    }

    /// The second request of `incomingCalls` and `outgoingCalls`, `None` for the others.
    pub fn calls_method(&self) -> Option<&'static str> {
        match self.operation.as_str() {
            "incomingCalls" => Some("callHierarchy/incomingCalls"),
            "outgoingCalls" => Some("callHierarchy/outgoingCalls"),
            _ => None,
        }
    }
}

/// Claude Code's message for a file larger than a server is sent.
pub fn too_large_message(bytes: u64) -> String {
    format!(
        "File too large for LSP analysis ({}MB exceeds 10MB limit)",
        bytes.div_ceil(1_000_000)
    )
}

/// Claude Code's message when no server is declared for the file's extension.
pub fn no_server_message(file_path: &str) -> String {
    let name = file_path.rsplit(['/', '\\']).next().unwrap_or(file_path);
    let extension = match name.rfind('.') {
        Some(dot) if dot > 0 => &name[dot..],
        _ => "",
    };
    format!("No LSP server available for file type: {extension}")
}

/// The result of an `LSP` call: the text for the model and Claude Code's `tool_response`.
#[derive(Debug, Clone, PartialEq)]
pub struct LspResult {
    pub text: String,
    pub tool_response: Value,
}

impl LspResult {
    /// A result that is only a message, without counts.
    pub fn message(input: &LspInput, text: String) -> Self {
        Self {
            tool_response: json!({
                "operation": input.operation,
                "result": text,
                "filePath": input.file_path,
            }),
            text,
        }
    }
}

/// The path a `file://` URI names, read as Claude Code reads it: the scheme cut off and
/// percent escapes decoded where they decode to UTF-8.
pub fn uri_path(uri: &str) -> String {
    let path = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = path.as_bytes();
    let path = if bytes.len() >= 3
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
    {
        &path[1..]
    } else {
        path
    };
    percent_decode(path).unwrap_or_else(|| path.to_string())
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The files the locations of `result` are in, for the operations whose results in files
/// Git ignores are left out; empty for the others.
pub fn location_paths(operation: &str, result: &Value) -> Vec<String> {
    let Some(items) = filtered_items(operation, result) else {
        return Vec::new();
    };
    let paths: BTreeSet<String> = items
        .iter()
        .filter_map(|item| item_uri(operation, item))
        .map(uri_path)
        .collect();
    paths.into_iter().collect()
}

/// `result` without the locations in the files `ignored`.
pub fn without_ignored(operation: &str, result: Value, ignored: &HashSet<String>) -> Value {
    if ignored.is_empty() || filtered_items(operation, &result).is_none() {
        return result;
    }
    let Value::Array(items) = result else {
        return result;
    };
    Value::Array(
        items
            .into_iter()
            .filter(|item| {
                item_uri(operation, item).is_none_or(|uri| !ignored.contains(&uri_path(uri)))
            })
            .collect(),
    )
}

fn filtered_items<'a>(operation: &str, result: &'a Value) -> Option<&'a Vec<Value>> {
    matches!(
        operation,
        "findReferences" | "goToDefinition" | "goToImplementation" | "workspaceSymbol"
    )
    .then(|| result.as_array())
    .flatten()
}

fn item_uri<'a>(operation: &str, item: &'a Value) -> Option<&'a str> {
    if operation == "workspaceSymbol" {
        return uri_of(item.get("location")?);
    }
    item.get("targetUri")
        .and_then(Value::as_str)
        .filter(|uri| !uri.is_empty())
        .or_else(|| uri_of(item))
}

fn uri_of(value: &Value) -> Option<&str> {
    value
        .get("uri")
        .and_then(Value::as_str)
        .filter(|uri| !uri.is_empty())
}

/// Formats a server's answer as Claude Code does, paths shortened against `cwd`.
pub fn format_result(input: &LspInput, result: &Value, cwd: &str) -> LspResult {
    let (text, results, files) = match input.operation.as_str() {
        "goToDefinition" | "goToImplementation" => definitions(result, cwd),
        "findReferences" => references(result, cwd),
        "hover" => {
            let found = usize::from(!result.is_null());
            (hover(result), found, found)
        }
        "documentSymbol" => document_symbols(result, cwd),
        "workspaceSymbol" => workspace_symbols(result, cwd, NO_WORKSPACE_SYMBOLS),
        "prepareCallHierarchy" => call_hierarchy_items(result, cwd),
        "incomingCalls" => calls(result, cwd, "from", "incoming", "calls at"),
        _ => calls(result, cwd, "to", "outgoing", "called from"),
    };
    LspResult {
        tool_response: json!({
            "operation": input.operation,
            "result": text,
            "filePath": input.file_path,
            "resultCount": results,
            "fileCount": files,
        }),
        text,
    }
}

/// A location's URI and the 0-based line and character it starts at; a `LocationLink`
/// counts by its target.
fn location(item: &Value) -> Option<(&str, u64, u64)> {
    let (uri, range) = match item.get("targetUri") {
        Some(uri) => (
            uri.as_str()?,
            item.get("targetSelectionRange")
                .filter(|range| !range.is_null())
                .or_else(|| item.get("targetRange")),
        ),
        None => (item.get("uri")?.as_str()?, item.get("range")),
    };
    if uri.is_empty() {
        return None;
    }
    let (line, character) = start(range);
    Some((uri, line, character))
}

fn start(range: Option<&Value>) -> (u64, u64) {
    let start = range.and_then(|range| range.get("start"));
    let number = |name: &str| {
        start
            .and_then(|start| start.get(name))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    (number("line"), number("character"))
}

fn files_of<'a>(uris: impl Iterator<Item = &'a str>) -> usize {
    uris.collect::<HashSet<_>>().len()
}

/// A URI as a path: relative to `cwd` when that is shorter and does not climb two levels.
fn format_uri(uri: &str, cwd: &str) -> String {
    let path = uri_path(uri);
    if !cwd.is_empty() {
        let relative = relative_path(cwd, &path).replace('\\', "/");
        if relative.len() < path.len() && !relative.starts_with("../../") {
            return relative;
        }
    }
    path.replace('\\', "/")
}

/// `path` relative to the directory `from`, as Node's `path.relative` gives it for two
/// absolute POSIX paths.
fn relative_path(from: &str, path: &str) -> String {
    let parts = |text: &str| -> Vec<String> {
        text.split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect()
    };
    let (from, path) = (parts(from), parts(path));
    let common = from
        .iter()
        .zip(&path)
        .take_while(|(left, right)| left == right)
        .count();
    let mut relative: Vec<&str> = vec![".."; from.len() - common];
    relative.extend(path[common..].iter().map(String::as_str));
    relative.join("/")
}

fn format_location((uri, line, character): (&str, u64, u64), cwd: &str) -> String {
    format!("{}:{}:{}", format_uri(uri, cwd), line + 1, character + 1)
}

/// Items in the order of the files they are in, each file with its items in order.
fn by_file<'a, T>(items: impl Iterator<Item = (&'a str, T)>, cwd: &str) -> Vec<(String, Vec<T>)> {
    let mut files: Vec<(String, Vec<T>)> = Vec::new();
    for (uri, item) in items {
        let path = format_uri(uri, cwd);
        match files.iter_mut().find(|(file, _)| *file == path) {
            Some((_, group)) => group.push(item),
            None => files.push((path, vec![item])),
        }
    }
    files
}

fn definitions(result: &Value, cwd: &str) -> (String, usize, usize) {
    let locations: Vec<_> = match result {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().filter_map(location).collect(),
        single => location(single).into_iter().collect(),
    };
    let files = files_of(locations.iter().map(|(uri, ..)| *uri));
    let text = match locations.as_slice() {
        [] => NO_DEFINITION.to_string(),
        [only] => format!("Defined in {}", format_location(*only, cwd)),
        many => format!(
            "Found {} definitions:\n{}",
            many.len(),
            many.iter()
                .map(|location| format!("  {}", format_location(*location, cwd)))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    };
    (text, locations.len(), files)
}

fn references(result: &Value, cwd: &str) -> (String, usize, usize) {
    let locations: Vec<_> = result
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(location)
        .collect();
    let files = files_of(locations.iter().map(|(uri, ..)| *uri));
    let text = match locations.as_slice() {
        [] => NO_REFERENCES.to_string(),
        [only] => format!("Found 1 reference:\n  {}", format_location(*only, cwd)),
        many => {
            let grouped = by_file(many.iter().map(|location| (location.0, *location)), cwd);
            let mut lines = vec![format!(
                "Found {} references across {} files:",
                many.len(),
                grouped.len()
            )];
            for (file, locations) in grouped {
                lines.push(format!("\n{file}:"));
                for (_, line, character) in locations {
                    lines.push(format!("  Line {}:{}", line + 1, character + 1));
                }
            }
            lines.join("\n")
        }
    };
    (text, locations.len(), files)
}

fn hover(result: &Value) -> String {
    if result.is_null() {
        return NO_HOVER.to_string();
    }
    let marked = |item: &Value| match item {
        Value::String(text) => text.clone(),
        other => other
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    };
    let content = match result.get("contents") {
        Some(Value::Array(items)) => items.iter().map(marked).collect::<Vec<_>>().join("\n\n"),
        Some(contents) => marked(contents),
        None => String::new(),
    };
    match result.get("range").filter(|range| !range.is_null()) {
        Some(range) => {
            let (line, character) = start(Some(range));
            format!("Hover info at {}:{}:\n\n{content}", line + 1, character + 1)
        }
        None => content,
    }
}

fn symbol_kind(symbol: &Value) -> &'static str {
    const KINDS: [&str; 26] = [
        "File",
        "Module",
        "Namespace",
        "Package",
        "Class",
        "Method",
        "Property",
        "Field",
        "Constructor",
        "Enum",
        "Interface",
        "Function",
        "Variable",
        "Constant",
        "String",
        "Number",
        "Boolean",
        "Array",
        "Object",
        "Key",
        "Null",
        "EnumMember",
        "Struct",
        "Event",
        "Operator",
        "TypeParameter",
    ];
    symbol
        .get("kind")
        .and_then(Value::as_u64)
        .and_then(|kind| usize::try_from(kind).ok())
        .and_then(|kind| KINDS.get(kind.checked_sub(1)?))
        .copied()
        .unwrap_or("Unknown")
}

fn name_of(symbol: &Value) -> &str {
    symbol
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn text_field<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value
        .get(name)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

fn document_symbols(result: &Value, cwd: &str) -> (String, usize, usize) {
    let symbols = result.as_array().map(Vec::as_slice).unwrap_or_default();
    let Some(first) = symbols.first() else {
        return (NO_DOCUMENT_SYMBOLS.to_string(), 0, 0);
    };
    // A server may answer with the flat form workspace symbols have.
    if first.get("location").is_some() {
        let (text, _, _) = workspace_symbols(result, cwd, NO_WORKSPACE_SYMBOLS);
        return (text, symbols.len(), 1);
    }
    fn node(symbol: &Value, indent: usize, lines: &mut Vec<String>) -> usize {
        let mut line = format!(
            "{}{} ({})",
            "  ".repeat(indent),
            name_of(symbol),
            symbol_kind(symbol)
        );
        if let Some(detail) = text_field(symbol, "detail") {
            line.push_str(&format!(" {detail}"));
        }
        line.push_str(&format!(" - Line {}", start(symbol.get("range")).0 + 1));
        lines.push(line);
        let children = symbol.get("children").and_then(Value::as_array);
        1 + children
            .into_iter()
            .flatten()
            .map(|child| node(child, indent + 1, lines))
            .sum::<usize>()
    }
    let mut lines = vec!["Document symbols:".to_string()];
    let count = symbols
        .iter()
        .map(|symbol| node(symbol, 0, &mut lines))
        .sum();
    (lines.join("\n"), count, 1)
}

fn workspace_symbols(result: &Value, cwd: &str, none: &str) -> (String, usize, usize) {
    let symbols: Vec<(&str, &Value)> = result
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|symbol| Some((uri_of(symbol.get("location")?)?, symbol)))
        .collect();
    if symbols.is_empty() {
        return (none.to_string(), 0, 0);
    }
    let files = files_of(symbols.iter().map(|(uri, _)| *uri));
    let mut lines = vec![format!(
        "Found {} {} in workspace:",
        symbols.len(),
        plural(symbols.len(), "symbol")
    )];
    for (file, symbols) in by_file(symbols.iter().copied(), cwd) {
        lines.push(format!("\n{file}:"));
        for symbol in symbols {
            let line = start(symbol.get("location").and_then(|at| at.get("range"))).0 + 1;
            let mut text = format!(
                "  {} ({}) - Line {line}",
                name_of(symbol),
                symbol_kind(symbol)
            );
            if let Some(container) = text_field(symbol, "containerName") {
                text.push_str(&format!(" in {container}"));
            }
            lines.push(text);
        }
    }
    (lines.join("\n"), symbols.len(), files)
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        word.to_string()
    } else {
        format!("{word}s")
    }
}

fn call_hierarchy_item(item: &Value, cwd: &str) -> String {
    let kind = symbol_kind(item);
    let Some(uri) = uri_of(item) else {
        return format!("{} ({kind}) - <unknown location>", name_of(item));
    };
    let mut text = format!(
        "{} ({kind}) - {}:{}",
        name_of(item),
        format_uri(uri, cwd),
        start(item.get("range")).0 + 1
    );
    if let Some(detail) = text_field(item, "detail") {
        text.push_str(&format!(" [{detail}]"));
    }
    text
}

fn call_hierarchy_items(result: &Value, cwd: &str) -> (String, usize, usize) {
    let items = result.as_array().map(Vec::as_slice).unwrap_or_default();
    let files = files_of(items.iter().filter_map(uri_of));
    let text = match items {
        [] => NO_CALL_HIERARCHY_ITEM.to_string(),
        [only] => format!("Call hierarchy item: {}", call_hierarchy_item(only, cwd)),
        many => {
            let mut lines = vec![format!("Found {} call hierarchy items:", many.len())];
            lines.extend(
                many.iter()
                    .map(|item| format!("  {}", call_hierarchy_item(item, cwd))),
            );
            lines.join("\n")
        }
    };
    (text, items.len(), files)
}

/// Incoming calls (`end` is `from`) or outgoing calls (`end` is `to`).
fn calls(
    result: &Value,
    cwd: &str,
    end: &str,
    direction: &str,
    sites_label: &str,
) -> (String, usize, usize) {
    let calls = result.as_array().map(Vec::as_slice).unwrap_or_default();
    if calls.is_empty() {
        let text = if end == "from" {
            "No incoming calls found (nothing calls this function)"
        } else {
            "No outgoing calls found (this function calls nothing)"
        };
        return (text.to_string(), 0, 0);
    }
    let known: Vec<(&str, &Value)> = calls
        .iter()
        .filter_map(|call| {
            let other = call.get(end).filter(|other| !other.is_null())?;
            Some((
                other.get("uri").and_then(Value::as_str).unwrap_or_default(),
                call,
            ))
        })
        .collect();
    let files = files_of(
        known
            .iter()
            .map(|(uri, _)| *uri)
            .filter(|uri| !uri.is_empty()),
    );
    let mut lines = vec![format!(
        "Found {} {direction} {}:",
        calls.len(),
        plural(calls.len(), "call")
    )];
    let shown = |uri: &str| {
        if uri.is_empty() {
            "<unknown location>".to_string()
        } else {
            format_uri(uri, cwd)
        }
    };
    let mut grouped: Vec<(String, Vec<&Value>)> = Vec::new();
    for (uri, call) in known {
        let file = shown(uri);
        match grouped.iter_mut().find(|(path, _)| *path == file) {
            Some((_, group)) => group.push(call),
            None => grouped.push((file, vec![call])),
        }
    }
    for (file, calls) in grouped {
        lines.push(format!("\n{file}:"));
        for call in calls {
            let other = &call[end];
            let mut text = format!(
                "  {} ({}) - Line {}",
                name_of(other),
                symbol_kind(other),
                start(other.get("range")).0 + 1
            );
            let sites: Vec<String> = call
                .get("fromRanges")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|range| {
                    let (line, character) = start(Some(range));
                    format!("{}:{}", line + 1, character + 1)
                })
                .collect();
            if !sites.is_empty() {
                text.push_str(&format!(" [{sites_label}: {}]", sites.join(", ")));
            }
            lines.push(text);
        }
    }
    (lines.join("\n"), calls.len(), files)
}

#[cfg(test)]
#[path = "lsp_tests.rs"]
mod tests;
