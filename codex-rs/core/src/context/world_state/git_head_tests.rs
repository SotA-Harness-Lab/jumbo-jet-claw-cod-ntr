// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::super::WorldState;
use super::*;
use codex_protocol::models::FunctionCallOutputPayload;
use pretty_assertions::assert_eq;
use serde_json::json;

fn head(root: &str, branch: Option<&str>, commit: &str) -> HeadRef {
    HeadRef {
        root: root.to_string(),
        branch: branch.map(str::to_string),
        commit: commit.to_string(),
    }
}

fn message(role: &str, text: &str) -> ResponseItem {
    serde_json::from_value(json!({
        "type": "message",
        "role": role,
        "content": [{ "type": if role == "assistant" { "output_text" } else { "input_text" }, "text": text }],
    }))
    .expect("message")
}

fn call(name: &str, arguments: Value) -> ResponseItem {
    serde_json::from_value(json!({
        "type": "function_call",
        "name": name,
        "arguments": arguments.to_string(),
        "call_id": "call",
    }))
    .expect("call")
}

fn output() -> ResponseItem {
    serde_json::from_value(json!({
        "type": "function_call_output",
        "call_id": "call",
        "output": FunctionCallOutputPayload::from_text("done".to_string()),
    }))
    .expect("output")
}

/// Looks at HEAD once: the notes it gives, with what is recorded afterwards in `recorded`.
fn look(
    recorded: &mut Option<WorldStateSnapshot>,
    current: Option<HeadRef>,
    history: &[ResponseItem],
    new_window: bool,
) -> Vec<String> {
    let mut state = WorldState::default();
    state.add_section(GitHeadState::new(
        current,
        recorded.as_ref(),
        history.iter(),
    ));
    let (snapshot, updates) = if new_window {
        state.render_full()
    } else {
        state.render_history_diff(recorded.as_ref(), history)
    };
    *recorded = Some(snapshot);
    updates
        .into_iter()
        .filter_map(|update| update.content.into_fragment().ok())
        .map(|fragment| match fragment.render() {
            ContentItem::InputText { text } => text,
            other => panic!("unexpected content: {other:?}"),
        })
        .collect()
}

fn note(changes: &str) -> String {
    format!(
        "<git_head_change>\n{}\n</git_head_change>",
        format_args!(
            codex_prompt_texts::text!("core/context/world_state/git_head/body.md"),
            changes
        )
    )
}

#[test]
fn a_change_is_told_once_and_the_first_state_never() {
    let history = [message("user", "go on")];
    let mut recorded = None;
    let main = || Some(head("/repo", Some("main"), "1111111111111111"));

    assert_eq!(
        look(&mut recorded, main(), &history, /*new_window*/ true),
        Vec::<String>::new()
    );
    assert_eq!(
        look(&mut recorded, main(), &history, /*new_window*/ false),
        Vec::<String>::new()
    );
    let moved = || Some(head("/repo", Some("topic"), "2222222222222222"));
    assert_eq!(
        look(&mut recorded, moved(), &history, /*new_window*/ false),
        vec![note(
            "- Branch: `main` -> `topic`\n- HEAD: 1111111111 -> 2222222222"
        )]
    );
    assert_eq!(
        look(&mut recorded, moved(), &history, /*new_window*/ false),
        Vec::<String>::new()
    );
    assert_eq!(
        look(
            &mut recorded,
            Some(head("/repo", None, "2222222222222222")),
            &history,
            /*new_window*/ false,
        ),
        vec![note("- Branch: `topic` -> none (detached HEAD)")]
    );
}

#[test]
fn a_change_across_a_failed_look_or_a_new_window_is_told() {
    let history = [message("user", "go on")];
    for new_window in [false, true] {
        let mut recorded = None;
        look(
            &mut recorded,
            Some(head("/repo", Some("main"), "1111111111")),
            &history,
            /*new_window*/ true,
        );
        assert_eq!(
            look(&mut recorded, None, &history, new_window),
            Vec::<String>::new()
        );
        assert_eq!(
            look(
                &mut recorded,
                Some(head("/repo", Some("main"), "2222222222")),
                &history,
                new_window
            ),
            vec![note("- HEAD: 1111111111 -> 2222222222")]
        );
    }
}

#[test]
fn another_repository_starts_anew() {
    let history = [message("user", "go on")];
    let mut recorded = None;
    look(
        &mut recorded,
        Some(head("/one", Some("main"), "1111111111")),
        &history,
        /*new_window*/ true,
    );
    let other = || Some(head("/two", Some("dev"), "2222222222"));
    assert_eq!(
        look(&mut recorded, other(), &history, /*new_window*/ false),
        Vec::<String>::new()
    );
    assert_eq!(
        look(&mut recorded, other(), &history, /*new_window*/ false),
        Vec::<String>::new()
    );
}

#[test]
fn a_git_command_of_the_model_s_explains_the_change_right_after_it() {
    let bash = |command: &str| call("Bash", json!({ "command": command }));
    let explained: &[Vec<ResponseItem>] = &[
        vec![bash("git -C /repo commit -m x"), output()],
        vec![bash("cd /repo\ngit switch topic"), output()],
        vec![bash("gh pr checkout 3"), output()],
        vec![
            call("shell", json!({ "command": ["git", "pull"] })),
            output(),
        ],
        // Two calls of one response, the second without Git; a message steered in after them.
        vec![
            bash("git rebase main"),
            bash("ls"),
            output(),
            output(),
            message("user", "and the tests?"),
        ],
    ];
    for history in explained {
        assert!(last_calls_move_head(history.iter()), "{history:?}");
    }
    let unexplained: &[Vec<ResponseItem>] = &[
        vec![],
        vec![bash("git status"), output()],
        vec![bash("make release"), output()],
        vec![
            call(
                "Write",
                json!({ "file_path": "/repo/a.md", "content": "run git commit" }),
            ),
            output(),
        ],
        // Accounted for before the model's later answer, or before its later call.
        vec![
            bash("git commit -m x"),
            output(),
            message("assistant", "Committed."),
            message("user", "go on"),
        ],
        vec![bash("git commit -m x"), output(), bash("ls"), output()],
    ];
    for history in unexplained {
        assert!(!last_calls_move_head(history.iter()), "{history:?}");
    }
}

#[test]
fn a_change_the_model_made_is_recorded_without_a_note() {
    let asked = [message("user", "commit")];
    let committed = [
        message("user", "commit"),
        call("Bash", json!({ "command": "git commit -m x" })),
        output(),
    ];
    let mut recorded = None;
    look(
        &mut recorded,
        Some(head("/repo", Some("main"), "1111111111")),
        &asked,
        /*new_window*/ true,
    );
    let moved = || Some(head("/repo", Some("main"), "2222222222"));
    assert_eq!(
        look(
            &mut recorded,
            moved(),
            &committed,
            /*new_window*/ false
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        look(&mut recorded, moved(), &asked, /*new_window*/ false),
        Vec::<String>::new()
    );
}
