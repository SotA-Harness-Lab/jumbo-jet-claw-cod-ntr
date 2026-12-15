// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::json;

use super::PermissionUpdate;
use super::RuleChange;
use super::SessionPermissionRules;
use super::UpdateDestination;
use super::apply_rule_change;
use super::apply_to_settings_file;
use super::destination_file;
use super::parse_permission_update;
use super::rule_text;
use crate::PermissionDecision;

#[test]
fn an_entry_reads_as_rules_written_as_a_settings_file_holds_them() {
    assert_eq!(
        parse_permission_update(&json!({
            "type": "addRules",
            "rules": [
                {"toolName": "Bash", "ruleContent": "echo (hi)"},
                {"toolName": "WebSearch"}
            ],
            "behavior": "allow",
            "destination": "localSettings"
        })),
        Ok(PermissionUpdate::Rules {
            change: RuleChange::Add,
            rules: vec![r"Bash(echo \(hi\))".to_string(), "WebSearch".to_string()],
            behavior: PermissionDecision::Allow,
            destination: UpdateDestination::LocalSettings,
        })
    );
    assert_eq!(
        parse_permission_update(
            &json!({"type": "setMode", "mode": "acceptEdits", "destination": "session"})
        ),
        Ok(PermissionUpdate::NotApplied {
            kind: "setMode".to_string()
        })
    );
    assert_eq!(
        parse_permission_update(
            &json!({"type": "addRules", "rules": [], "behavior": "allow", "destination": "cloud"})
        ),
        Err("unknown permission update destination `cloud`".to_string())
    );
    assert_eq!(rule_text("Read", Some(r"C:\x")), r"Read(C:\\x)");
}

#[test]
fn rules_are_added_once_replaced_and_removed_as_claude_code_compares_them() {
    let mut list = vec!["Bash(*)".to_string()];
    assert!(!apply_rule_change(
        &mut list,
        RuleChange::Add,
        &["Bash".to_string()]
    ));
    assert!(apply_rule_change(
        &mut list,
        RuleChange::Add,
        &["Read".to_string(), "Read".to_string()]
    ));
    assert_eq!(list, vec!["Bash(*)".to_string(), "Read".to_string()]);
    assert!(apply_rule_change(
        &mut list,
        RuleChange::Remove,
        &["Bash".to_string()]
    ));
    assert_eq!(list, vec!["Read".to_string()]);
    assert!(apply_rule_change(
        &mut list,
        RuleChange::Replace,
        &["Write".to_string()]
    ));
    assert_eq!(list, vec!["Write".to_string()]);

    let mut session = SessionPermissionRules::default();
    assert!(session.apply(
        RuleChange::Add,
        &["Bash(rm *)".to_string()],
        PermissionDecision::Deny
    ));
    assert_eq!(session.deny, vec!["Bash(rm *)".to_string()]);
    assert!(!session.is_empty());
}

#[test]
fn a_settings_file_keeps_what_else_it_holds() {
    let dir = tempfile::tempdir().expect("temp dir");
    let project = dir.path();
    let path =
        destination_file(UpdateDestination::LocalSettings, None, project).expect("a project file");
    assert_eq!(path, project.join(".claude").join("settings.local.json"));

    // Created with its directory.
    assert!(
        apply_to_settings_file(
            &path,
            RuleChange::Add,
            &["Bash(npm test)".to_string()],
            PermissionDecision::Allow
        )
        .expect("write")
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&path).unwrap())
            .unwrap(),
        json!({"permissions": {"allow": ["Bash(npm test)"]}})
    );

    std::fs::write(
        &path,
        r#"{"env": {"A": "1"}, "permissions": {"allow": ["Read"], "deny": ["WebFetch"]}}"#,
    )
    .unwrap();
    assert!(
        apply_to_settings_file(
            &path,
            RuleChange::Add,
            &["Bash(npm test)".to_string()],
            PermissionDecision::Allow
        )
        .expect("write")
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.ends_with("}\n"), "{text}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).unwrap(),
        json!({
            "env": {"A": "1"},
            "permissions": {"allow": ["Read", "Bash(npm test)"], "deny": ["WebFetch"]}
        })
    );
    // Nothing to change: the file is not written.
    assert!(
        !apply_to_settings_file(
            &path,
            RuleChange::Add,
            &["Read(*)".to_string()],
            PermissionDecision::Allow
        )
        .expect("read")
    );

    std::fs::write(&path, r#"{"permissions": {"allow": "Read"}}"#).unwrap();
    assert!(
        apply_to_settings_file(
            &path,
            RuleChange::Add,
            &["Bash".to_string()],
            PermissionDecision::Allow
        )
        .is_err()
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"{"permissions": {"allow": "Read"}}"#
    );
    assert_eq!(
        destination_file(UpdateDestination::Session, None, project),
        None
    );
}

#[test]
fn session_rules_decide_as_rules_of_a_file_do() {
    let mut session = SessionPermissionRules::default();
    session.apply(
        RuleChange::Add,
        &["Bash(npm test)".to_string()],
        PermissionDecision::Allow,
    );
    session.apply(
        RuleChange::Add,
        &["WebFetch".to_string()],
        PermissionDecision::Deny,
    );
    let rules = crate::PermissionRules::default().with_session_rules(&session);
    let cwd = std::path::Path::new("/repo");
    assert_eq!(
        rules.evaluate(
            "Bash",
            crate::ToolInput::Command {
                command: "npm test",
                cwd
            }
        ),
        crate::RuleVerdict::Allow {
            rule: "Bash(npm test)".to_string()
        }
    );
    assert!(matches!(
        rules.evaluate("WebFetch", crate::ToolInput::Url("https://example.com")),
        crate::RuleVerdict::Deny { .. }
    ));
    // A hook's allow for the session is no rule of the user's own file.
    assert!(
        rules.without_project_allow_rules().evaluate(
            "Bash",
            crate::ToolInput::Command {
                command: "npm test",
                cwd
            }
        ) == crate::RuleVerdict::NoMatch
    );
}
