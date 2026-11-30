// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::collections::HashSet;

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

const CWD: &str = "/work/project";

fn input(operation: &str) -> LspInput {
    LspInput {
        operation: operation.to_string(),
        file_path: "src/a.rs".to_string(),
        line: 3,
        character: 5,
        query: None,
    }
}

fn at(uri: &str, line: u64, character: u64) -> Value {
    json!({"uri": uri, "range": {
        "start": {"line": line, "character": character},
        "end": {"line": line, "character": character + 1},
    }})
}

fn text(operation: &str, result: Value) -> String {
    format_result(&input(operation), &result, CWD).text
}

#[test]
fn parses_the_input_and_refuses_what_the_schema_refuses() {
    let parsed = LspInput::parse(json!({
        "operation": "workspaceSymbol", "filePath": "a.rs", "line": "2", "character": 1,
        "query": "main",
    }))
    .expect("valid");
    assert_eq!(parsed.line, 2);
    assert_eq!(parsed.query.as_deref(), Some("main"));
    for invalid in [
        json!({"operation": "rename", "filePath": "a.rs", "line": 1, "character": 1}),
        json!({"operation": "hover", "filePath": "a.rs", "line": 0, "character": 1}),
        json!({"operation": "hover", "filePath": "a.rs", "line": 1}),
        json!({"operation": "hover", "filePath": "a.rs", "line": 1, "character": 1.5}),
        json!({"operation": "hover", "filePath": "a.rs", "line": 1, "character": 1, "x": 1}),
    ] {
        let error = LspInput::parse(invalid.clone()).expect_err("refused");
        assert!(
            error.starts_with("InputValidationError: LSP failed"),
            "{invalid}: {error}"
        );
    }
}

#[test]
fn requests_count_positions_from_zero() {
    let uri = "file:///work/project/src/a.rs";
    assert_eq!(
        input("findReferences").request(uri),
        (
            "textDocument/references",
            json!({
                "textDocument": {"uri": uri},
                "position": {"line": 2, "character": 4},
                "context": {"includeDeclaration": true},
            })
        )
    );
    assert_eq!(
        input("documentSymbol").request(uri),
        (
            "textDocument/documentSymbol",
            json!({"textDocument": {"uri": uri}})
        )
    );
    let mut symbols = input("workspaceSymbol");
    assert_eq!(
        symbols.request(uri),
        ("workspace/symbol", json!({"query": ""}))
    );
    symbols.query = Some("Foo".to_string());
    assert_eq!(symbols.request(uri).1, json!({"query": "Foo"}));
    assert_eq!(
        input("incomingCalls").request(uri).0,
        "textDocument/prepareCallHierarchy"
    );
    assert_eq!(
        input("incomingCalls").calls_method(),
        Some("callHierarchy/incomingCalls")
    );
    assert_eq!(
        input("outgoingCalls").calls_method(),
        Some("callHierarchy/outgoingCalls")
    );
    assert_eq!(input("hover").calls_method(), None);
}

#[test]
fn formats_definitions() {
    assert_eq!(text("goToDefinition", Value::Null), NO_DEFINITION);
    assert_eq!(text("goToDefinition", json!([])), NO_DEFINITION);
    assert_eq!(
        text("goToDefinition", at("file:///work/project/src/b.rs", 9, 4)),
        "Defined in src/b.rs:10:5"
    );
    let link = json!({
        "targetUri": "file:///work/project/src/my%20file.rs",
        "targetRange": {"start": {"line": 0, "character": 0}},
        "targetSelectionRange": {"start": {"line": 1, "character": 2}},
    });
    let result = format_result(
        &input("goToImplementation"),
        &json!([link, at("file:///elsewhere/deep/c.rs", 0, 0)]),
        CWD,
    );
    assert_eq!(
        result.text,
        "Found 2 definitions:\n  src/my file.rs:2:3\n  /elsewhere/deep/c.rs:1:1"
    );
    assert_eq!(result.tool_response["resultCount"], 2);
    assert_eq!(result.tool_response["fileCount"], 2);
}

#[test]
fn formats_references_grouped_by_file() {
    assert_eq!(text("findReferences", json!([])), NO_REFERENCES);
    assert_eq!(
        text(
            "findReferences",
            json!([at("file:///work/project/a.rs", 0, 0)])
        ),
        "Found 1 reference:\n  a.rs:1:1"
    );
    assert_eq!(
        text(
            "findReferences",
            json!([
                at("file:///work/project/a.rs", 0, 0),
                at("file:///work/other/b.rs", 4, 2),
                at("file:///work/project/a.rs", 7, 1),
            ])
        ),
        "Found 3 references across 2 files:\n\na.rs:\n  Line 1:1\n  Line 8:2\n\n../other/b.rs:\n  Line 5:3"
    );
}

#[test]
fn formats_hover() {
    assert_eq!(text("hover", Value::Null), NO_HOVER);
    assert_eq!(text("hover", json!({"contents": "plain"})), "plain");
    assert_eq!(
        text(
            "hover",
            json!({
                "contents": [{"language": "rust", "value": "fn f()"}, "docs"],
                "range": {"start": {"line": 2, "character": 4}},
            })
        ),
        "Hover info at 3:5:\n\nfn f()\n\ndocs"
    );
    assert_eq!(
        text(
            "hover",
            json!({"contents": {"kind": "markdown", "value": "**f**"}})
        ),
        "**f**"
    );
}

#[test]
fn formats_symbols() {
    assert_eq!(text("documentSymbol", json!([])), NO_DOCUMENT_SYMBOLS);
    let nested = json!([{
        "name": "Foo", "kind": 5, "range": {"start": {"line": 0, "character": 0}},
        "children": [{
            "name": "bar", "kind": 6, "detail": "fn()",
            "range": {"start": {"line": 2, "character": 4}},
        }],
    }]);
    let result = format_result(&input("documentSymbol"), &nested, CWD);
    assert_eq!(
        result.text,
        "Document symbols:\nFoo (Class) - Line 1\n  bar (Method) fn() - Line 3"
    );
    assert_eq!(result.tool_response["resultCount"], 2);

    let flat = json!([
        {"name": "main", "kind": 12, "location": at("file:///work/project/a.rs", 4, 0)},
        {"name": "x", "kind": 99, "containerName": "main",
         "location": at("file:///work/project/a.rs", 5, 0)},
    ]);
    let expected = "Found 2 symbols in workspace:\n\na.rs:\n  main (Function) - Line 5\n  x (Unknown) - Line 6 in main";
    assert_eq!(text("workspaceSymbol", flat.clone()), expected);
    assert_eq!(text("documentSymbol", flat), expected);
    assert_eq!(text("workspaceSymbol", Value::Null), NO_WORKSPACE_SYMBOLS);
}

#[test]
fn formats_call_hierarchies() {
    let item = |name: &str, uri: &str, line: u64| {
        json!({"name": name, "kind": 12, "uri": uri,
               "range": {"start": {"line": line, "character": 0}}})
    };
    assert_eq!(
        text("prepareCallHierarchy", json!([])),
        NO_CALL_HIERARCHY_ITEM
    );
    let mut detailed = item("f", "file:///work/project/a.rs", 2);
    detailed["detail"] = json!("fn f()");
    assert_eq!(
        text("prepareCallHierarchy", json!([detailed])),
        "Call hierarchy item: f (Function) - a.rs:3 [fn f()]"
    );
    assert_eq!(
        text("incomingCalls", Value::Null),
        "No incoming calls found (nothing calls this function)"
    );
    assert_eq!(
        text(
            "incomingCalls",
            json!([{
                "from": item("caller", "file:///work/project/b.rs", 9),
                "fromRanges": [{"start": {"line": 11, "character": 4}},
                               {"start": {"line": 14, "character": 0}}],
            }])
        ),
        "Found 1 incoming call:\n\nb.rs:\n  caller (Function) - Line 10 [calls at: 12:5, 15:1]"
    );
    assert_eq!(
        text(
            "outgoingCalls",
            json!([
                {"to": item("g", "file:///work/project/b.rs", 0), "fromRanges": []},
                {"to": item("h", "file:///work/project/b.rs", 3),
                 "fromRanges": [{"start": {"line": 1, "character": 1}}]},
            ])
        ),
        "Found 2 outgoing calls:\n\nb.rs:\n  g (Function) - Line 1\n  h (Function) - Line 4 [called from: 2:2]"
    );
}

#[test]
fn leaves_out_locations_in_ignored_files() {
    let result = json!([
        at("file:///work/project/src/a.rs", 0, 0),
        at("file:///work/project/target/gen.rs", 0, 0),
    ]);
    assert_eq!(
        location_paths("findReferences", &result),
        vec!["/work/project/src/a.rs", "/work/project/target/gen.rs"]
    );
    assert_eq!(location_paths("hover", &result), Vec::<String>::new());
    let ignored = HashSet::from(["/work/project/target/gen.rs".to_string()]);
    assert_eq!(
        without_ignored("findReferences", result.clone(), &ignored),
        json!([at("file:///work/project/src/a.rs", 0, 0)])
    );
    assert_eq!(
        without_ignored("incomingCalls", result.clone(), &ignored),
        result
    );
}

#[test]
fn messages_for_files_no_server_takes() {
    assert_eq!(
        no_server_message("docs/notes.md"),
        "No LSP server available for file type: .md"
    );
    assert_eq!(
        no_server_message("Makefile"),
        "No LSP server available for file type: "
    );
    assert_eq!(
        too_large_message(10_000_001),
        "File too large for LSP analysis (11MB exceeds 10MB limit)"
    );
}
