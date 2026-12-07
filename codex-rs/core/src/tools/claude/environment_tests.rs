// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;
use std::sync::Arc;

use codex_tools::JsonSchema;
use codex_tools::ToolName;
use codex_utils_path_uri::PathUri;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

use super::ENVIRONMENT_ID;
use super::EnvironmentSelector;
use super::set_environment_id;
use super::without_environment_id;
use crate::environment_selection::TurnEnvironmentState;
use crate::function_tool::FunctionCallError;
use crate::session::step_context::StepContext;
use crate::session::tests::make_session_and_context;
use crate::tools::claude::file_state;
use crate::tools::claude::files::FileTarget;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolPayload;
use crate::tools::handlers::ENVIRONMENT_ID_DESCRIPTION;

fn respond(message: &str) -> FunctionCallError {
    FunctionCallError::RespondToModel(message.to_string())
}

#[test]
fn the_parameter_is_in_a_schema_only_when_the_turn_offers_it() {
    let mut properties = BTreeMap::new();
    EnvironmentSelector::new(/*description*/ None).add_parameter(&mut properties);
    assert!(properties.is_empty());

    EnvironmentSelector::new(Some(ENVIRONMENT_ID_DESCRIPTION)).add_parameter(&mut properties);
    assert_eq!(
        properties,
        BTreeMap::from([(
            "environment_id".to_string(),
            JsonSchema::string(Some(ENVIRONMENT_ID_DESCRIPTION.to_string())),
        )])
    );
}

#[test]
fn the_selector_is_taken_out_of_the_arguments_a_tool_parses() {
    let offered = EnvironmentSelector::new(Some(ENVIRONMENT_ID_DESCRIPTION));
    assert_eq!(
        offered.split(
            "Glob",
            json!({ "pattern": "*.rs", "environment_id": "remote" })
        ),
        Ok((json!({ "pattern": "*.rs" }), Some("remote".to_string())))
    );
    assert_eq!(
        offered.split("Glob", json!({ "pattern": "*.rs" })),
        Ok((json!({ "pattern": "*.rs" }), None))
    );
    assert_eq!(
        offered.split("Glob", json!({ "pattern": "*.rs", "environment_id": null })),
        Ok((json!({ "pattern": "*.rs" }), None))
    );
    let Err(FunctionCallError::RespondToModel(message)) =
        offered.split("Glob", json!({ "pattern": "*.rs", "environment_id": 7 }))
    else {
        panic!("an id that is not a string is refused");
    };
    assert!(
        message.contains(
            "The parameter `environment_id` type is expected as `string` but provided as `number`"
        ),
        "{message}"
    );
}

#[test]
fn the_environment_is_named_in_what_a_codex_tool_is_handed() {
    let mut arguments = json!({ "cmd": "ls" });
    set_environment_id(&mut arguments, None);
    assert_eq!(arguments, json!({ "cmd": "ls" }));
    set_environment_id(&mut arguments, Some("remote"));
    assert_eq!(
        arguments,
        json!({ "cmd": "ls", "environment_id": "remote" })
    );
    assert_eq!(without_environment_id(arguments), json!({ "cmd": "ls" }));
    assert_eq!(ENVIRONMENT_ID, "environment_id");
}

#[tokio::test]
async fn a_call_works_in_the_environment_it_names() {
    let (session, mut turn) = make_session_and_context().await;
    let primary = turn
        .initial_environments
        .resolve_env(/*target*/ None)
        .expect("the only environment")
        .selection
        .environment_id
        .clone();
    let mut other = turn.initial_environments.environments[0].clone();
    let TurnEnvironmentState::Ready(environment) = &mut other else {
        panic!("ready environment");
    };
    environment.selection.environment_id = "other".to_string();
    let other_cwd = PathUri::parse("file:///other/project").expect("cwd");
    environment.selection.cwd = other_cwd.clone();
    turn.initial_environments.environments.push(other);
    let session = Arc::new(session);
    let turn = Arc::new(turn);
    let invocation = |arguments: Value| ToolInvocation {
        session: Arc::clone(&session),
        step_context: StepContext::for_test(Arc::clone(&turn)),
        turn: Arc::clone(&turn),
        cancellation_token: tokio_util::sync::CancellationToken::new(),
        tracker: Arc::new(tokio::sync::Mutex::new(
            crate::turn_diff_tracker::TurnDiffTracker::new(),
        )),
        call_id: "call-read".into(),
        tool_name: ToolName::plain("Read"),
        source: crate::tools::context::ToolCallSource::Direct,
        payload: ToolPayload::Function {
            arguments: arguments.to_string(),
        },
        native_call: None,
        environments: Default::default(),
    };
    let offered = EnvironmentSelector::new(Some(ENVIRONMENT_ID_DESCRIPTION));

    // The environment the call names is the one its files, its permission checks and the
    // Codex runtime it is handed to find in the invocation.
    let mut named = invocation(json!({ "file_path": "notes.txt", "environment_id": "other" }));
    named.environments = offered
        .environments_for_input("Read", &named)
        .expect("the named environment");
    assert_eq!(named.environments.single_id(), Some("other"));
    assert_eq!(offered.delegated_id(&named), Some("other"));
    assert_eq!(
        offered.arguments("Read", &named),
        Ok(json!({ "file_path": "notes.txt" }))
    );
    let mut arguments = json!({ "path": "/other/project/a.png" });
    offered.pass_on(&named, &mut arguments);
    assert_eq!(
        arguments,
        json!({ "path": "/other/project/a.png", "environment_id": "other" })
    );
    let named_target = FileTarget::resolve(&named, "notes.txt").expect("file in `other`");
    assert_eq!(
        named_target.key(),
        file_state::key("other", &other_cwd.join("notes.txt").expect("path"))
    );

    // Without the parameter a call in a turn with several environments names none, and is
    // refused as Codex's tools refuse it.
    let unnamed = invocation(json!({ "file_path": "notes.txt" }));
    assert_eq!(
        offered.environments_for_input("Read", &unnamed).err(),
        Some(respond(
            "environment_id is required when multiple environments are selected."
        ))
    );

    let missing = invocation(json!({ "file_path": "notes.txt", "environment_id": "missing" }));
    assert_eq!(
        offered.environments_for_input("Read", &missing).err(),
        Some(respond("unknown turn environment id `missing`"))
    );

    // A turn that does not offer the parameter leaves the call to its only environment,
    // which the call may name; another one is refused, by the tool's own name.
    let (single_session, single_turn) = make_session_and_context().await;
    let single_session = Arc::new(single_session);
    let single_turn = Arc::new(single_turn);
    let single_invocation = |arguments: Value| ToolInvocation {
        session: Arc::clone(&single_session),
        step_context: StepContext::for_test(Arc::clone(&single_turn)),
        turn: Arc::clone(&single_turn),
        ..invocation(arguments)
    };
    let single = EnvironmentSelector::new(/*description*/ None);
    let single_named =
        single_invocation(json!({ "file_path": "notes.txt", "environment_id": "other" }));
    for tool in ["Bash", "Read"] {
        assert_eq!(
            single.environments_for_input(tool, &single_named).err(),
            Some(respond(&format!(
                "{tool} environment selection is unavailable for this turn"
            )))
        );
        assert_eq!(
            single.arguments(tool, &single_named).err(),
            Some(respond(&format!(
                "{tool} environment selection is unavailable for this turn"
            )))
        );
    }
    let mut only =
        single_invocation(json!({ "file_path": "notes.txt", "environment_id": primary }));
    only.environments = single
        .environments_for_input("Read", &only)
        .expect("the turn's only environment");
    assert_eq!(only.environments.single_id(), Some(primary.as_str()));
    assert_eq!(
        single.arguments("Read", &only),
        Ok(json!({ "file_path": "notes.txt" }))
    );
    assert_eq!(single.delegated_id(&only), None);
    let mut plain = single_invocation(json!({ "file_path": "notes.txt" }));
    plain.environments = single
        .environments_for_input("Read", &plain)
        .expect("the turn's only environment, unnamed");
    assert_eq!(plain.environments.single_id(), Some(primary.as_str()));
    assert_eq!(single.delegated_id(&plain), None);
}
