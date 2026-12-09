// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use super::*;
use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

fn model(id: &str, efforts: &[&str], default_effort: &str) -> ModelChoice {
    ModelChoice {
        id: id.to_string(),
        name: id.to_uppercase(),
        description: String::new(),
        efforts: efforts
            .iter()
            .map(|effort| ((*effort).to_string(), String::new()))
            .collect(),
        default_effort: default_effort.to_string(),
    }
}

fn settings() -> SessionSettings {
    SessionSettings {
        models: vec![
            model("big", &["low", "medium", "high"], "medium"),
            model("small", &["low", "medium"], "low"),
        ],
        model: "big".to_string(),
        effort: None,
        mode: MODE_WORKSPACE_WRITE,
        plan: false,
    }
}

fn encoded_options(settings: &SessionSettings) -> Value {
    serde_json::to_value(settings.config_options()).expect("options encode")
}

fn option<'a>(options: &'a Value, id: &str) -> &'a Value {
    options
        .as_array()
        .expect("options are a list")
        .iter()
        .find(|option| option["id"] == json!(id))
        .expect("option is offered")
}

#[test]
fn model_option_comes_first_as_a_select_of_category_model() {
    let options = encoded_options(&settings());
    assert_eq!(
        options[0],
        json!({
            "id": "model",
            "name": "Model",
            "category": "model",
            "type": "select",
            "currentValue": "big",
            "options": [
                { "value": "big", "name": "BIG" },
                { "value": "small", "name": "SMALL" },
            ],
        })
    );
}

#[test]
fn effort_mode_and_collaboration_are_offered() {
    let options = encoded_options(&settings());
    let effort = option(&options, "reasoning_effort");
    assert_eq!(effort["category"], json!("thought_level"));
    // No effort selected: the model's default is the current value.
    assert_eq!(effort["currentValue"], json!("medium"));

    let mode = option(&options, "mode");
    assert_eq!(mode["category"], json!("mode"));
    assert_eq!(mode["currentValue"], json!("workspace-write"));
    let ids: Vec<&str> = mode["options"]
        .as_array()
        .expect("mode choices")
        .iter()
        .filter_map(|choice| choice["value"].as_str())
        .collect();
    assert_eq!(
        ids,
        vec!["read-only", "workspace-write", "agent", "agent-full-access"]
    );

    assert_eq!(
        option(&options, "collaboration_mode")["currentValue"],
        json!("default")
    );
}

#[test]
fn modes_and_the_mode_option_show_the_same_selection() {
    let mut settings = settings();
    settings.mode = MODE_FULL_ACCESS;
    let modes = serde_json::to_value(settings.mode_state()).expect("modes encode");
    assert_eq!(modes["currentModeId"], json!("agent-full-access"));
    assert_eq!(
        option(&encoded_options(&settings), "mode")["currentValue"],
        modes["currentModeId"]
    );
    assert_eq!(modes["availableModes"].as_array().map(Vec::len), Some(4));
}

#[test]
fn a_model_outside_the_list_is_still_listed_as_current() {
    let mut settings = settings();
    settings.model = "custom".to_string();
    let options = encoded_options(&settings);
    assert_eq!(options[0]["currentValue"], json!("custom"));
    assert_eq!(
        options[0]["options"][0],
        json!({ "value": "custom", "name": "custom" })
    );
}

#[test]
fn selecting_a_model_updates_the_thread() {
    let (next, update) = settings()
        .select("t", "model", "small")
        .expect("offered model");
    assert_eq!(next.model, "small");
    assert_eq!(
        update,
        ThreadSettingsUpdateParams {
            thread_id: "t".to_string(),
            model: Some("small".to_string()),
            ..Default::default()
        }
    );
}

#[test]
fn an_effort_the_new_model_lacks_falls_back_to_its_default() {
    let mut settings = settings();
    settings.effort = Some("high".to_string());
    let (next, update) = settings
        .select("t", "model", "small")
        .expect("offered model");
    assert_eq!(next.effort, None);
    assert_eq!(update.effort, Some(ReasoningEffort::Low));
    assert_eq!(
        option(&encoded_options(&next), "reasoning_effort")["currentValue"],
        json!("low")
    );
}

#[test]
fn selecting_a_mode_sets_profile_policy_and_reviewer() {
    let cases = [
        (
            MODE_READ_ONLY,
            ":read-only",
            AskForApproval::OnRequest,
            ApprovalsReviewer::User,
        ),
        (
            MODE_WORKSPACE_WRITE,
            ":workspace",
            AskForApproval::OnRequest,
            ApprovalsReviewer::User,
        ),
        (
            MODE_AGENT,
            ":workspace",
            AskForApproval::OnRequest,
            ApprovalsReviewer::AutoReview,
        ),
        (
            MODE_FULL_ACCESS,
            ":danger-full-access",
            AskForApproval::Never,
            ApprovalsReviewer::User,
        ),
    ];
    for (mode, profile, approval_policy, reviewer) in cases {
        let (next, update) = settings().select("t", "mode", mode).expect("offered mode");
        assert_eq!(next.mode, mode);
        assert_eq!(
            update,
            ThreadSettingsUpdateParams {
                thread_id: "t".to_string(),
                permissions: Some(profile.to_string()),
                approval_policy: Some(approval_policy),
                approvals_reviewer: Some(reviewer),
                ..Default::default()
            }
        );
    }
}

#[test]
fn plan_mode_names_the_current_model() {
    let (next, update) = settings()
        .select("t", "collaboration_mode", "plan")
        .expect("offered value");
    assert!(next.plan);
    assert_eq!(
        update.collaboration_mode,
        Some(CollaborationMode {
            mode: ModeKind::Plan,
            settings: Settings {
                model: "big".to_string(),
                reasoning_effort: None,
                developer_instructions: None,
            },
        })
    );
}

#[test]
fn values_not_on_offer_change_nothing() {
    let settings = settings();
    for (config_id, value) in [
        ("model", "huge"),
        ("reasoning_effort", "ultra"),
        ("mode", "yolo"),
        ("collaboration_mode", "pair"),
        ("unknown", "x"),
    ] {
        let error = settings
            .select("t", config_id, value)
            .expect_err("not on offer");
        assert_eq!(error.code, crate::jsonrpc::INVALID_PARAMS);
    }
}

#[test]
fn thread_permissions_map_to_the_closest_mode() {
    let read_only = SandboxPolicy::ReadOnly {
        network_access: false,
    };
    let workspace = SandboxPolicy::WorkspaceWrite {
        writable_roots: Vec::new(),
        network_access: false,
        exclude_tmpdir_env_var: false,
        exclude_slash_tmp: false,
    };
    let full = SandboxPolicy::DangerFullAccess;
    assert_eq!(
        mode_for(
            AskForApproval::OnRequest,
            ApprovalsReviewer::User,
            &read_only
        ),
        MODE_READ_ONLY
    );
    assert_eq!(
        mode_for(
            AskForApproval::OnRequest,
            ApprovalsReviewer::User,
            &workspace
        ),
        MODE_WORKSPACE_WRITE
    );
    assert_eq!(
        mode_for(
            AskForApproval::OnRequest,
            ApprovalsReviewer::AutoReview,
            &workspace
        ),
        MODE_AGENT
    );
    assert_eq!(
        mode_for(AskForApproval::Never, ApprovalsReviewer::User, &full),
        MODE_FULL_ACCESS
    );
    assert!(is_mode("agent"));
    assert!(!is_mode("yolo"));
}
