// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use crate::exec_policy::AllowPrefixRules;
use crate::exec_policy::ExecApprovalRequest;
use crate::exec_policy::ExecPolicyManager;
use crate::sandboxing::SandboxPermissions;
use crate::tools::sandboxing::ExecApprovalRequirement;
use codex_execpolicy::Decision;
use codex_execpolicy::Policy;
use codex_execpolicy::PolicyParser;
use codex_execpolicy::RequirementsExecPolicy;
use codex_protocol::config_types::WindowsSandboxLevel;
use codex_protocol::models::PermissionProfile;
use codex_protocol::protocol::AskForApproval;
use pretty_assertions::assert_eq;
use std::sync::Arc;

fn parsed(source: &str) -> Policy {
    let mut parser = PolicyParser::new();
    parser.parse("test.rules", source).expect("parse policy");
    parser.build()
}

fn command(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_string()).collect()
}

/// The decision of `policy` for `words`, a command no rule covers being a prompt.
fn decision(policy: &Policy, words: &[&str]) -> Decision {
    policy
        .check(&command(words), &|_| Decision::Prompt)
        .decision
}

async fn requirement(
    manager: &ExecPolicyManager,
    words: &[&str],
    approval_policy: AskForApproval,
    permission_profile: PermissionProfile,
    sandbox_permissions: SandboxPermissions,
) -> ExecApprovalRequirement {
    let command = command(words);
    manager
        .create_exec_approval_requirement_for_command(ExecApprovalRequest {
            command: &command,
            approval_policy,
            permission_profile,
            environment_policy: None,
            windows_sandbox_level: WindowsSandboxLevel::Disabled,
            sandbox_permissions,
            prefix_rule: None,
            allow_prefix_rules: AllowPrefixRules::Honor,
        })
        .await
}

#[test]
fn the_user_s_forbidden_and_prompt_rules_are_left_out_and_the_rest_is_kept() {
    let policy = parsed(
        r#"
prefix_rule(pattern=["git", "push"], decision="forbidden")
prefix_rule(pattern=["cargo", "publish"], decision="prompt")
prefix_rule(pattern=["cargo"], decision="allow")
network_rule(host="example.com", protocol="https", decision="allow")
"#,
    );
    let manager = ExecPolicyManager::new(Arc::new(policy.clone()));

    let allowed = manager.for_claude_allowed_command().current();

    assert_eq!(
        [
            decision(&policy, &["git", "push"]),
            decision(&policy, &["cargo", "publish"]),
            decision(&allowed, &["git", "push"]),
            decision(&allowed, &["cargo", "publish"]),
        ],
        [
            Decision::Forbidden,
            Decision::Prompt,
            // No rule is left for it: Codex decides as for a command without rules.
            Decision::Prompt,
            // The `allow` rule for `cargo` is kept.
            Decision::Allow,
        ]
    );
    assert_eq!(allowed.network_rules(), policy.network_rules());
    // The session's own rules are untouched.
    assert_eq!(
        decision(&manager.current(), &["git", "push"]),
        Decision::Forbidden
    );
}

#[test]
fn required_rules_are_kept() {
    let required = parsed(r#"prefix_rule(pattern=["git", "push"], decision="forbidden")"#);
    let own = parsed(r#"prefix_rule(pattern=["git", "status"], decision="forbidden")"#);
    let manager = ExecPolicyManager::from_snapshot(
        Arc::new(own.merge_overlay(&required)),
        Some(Arc::new(RequirementsExecPolicy::new(required))),
    );

    let allowed = manager.for_claude_allowed_command().current();

    assert_eq!(
        [
            decision(&allowed, &["git", "push"]),
            decision(&allowed, &["git", "status"]),
        ],
        [Decision::Forbidden, Decision::Prompt]
    );
}

#[tokio::test]
async fn a_forbidden_command_runs_in_the_sandbox_and_is_asked_about_when_it_would_leave_it() {
    let manager = ExecPolicyManager::new(Arc::new(parsed(
        r#"prefix_rule(pattern=["mytool", "deploy"], decision="forbidden")"#,
    )));
    let allowed = manager.for_claude_allowed_command();
    let words = ["mytool", "deploy"];

    let forbidden = requirement(
        &manager,
        &words,
        AskForApproval::OnRequest,
        PermissionProfile::workspace_write(),
        SandboxPermissions::UseDefault,
    )
    .await;
    assert!(
        matches!(forbidden, ExecApprovalRequirement::Forbidden { .. }),
        "{forbidden:?}"
    );
    let in_sandbox = requirement(
        &allowed,
        &words,
        AskForApproval::OnRequest,
        PermissionProfile::workspace_write(),
        SandboxPermissions::UseDefault,
    )
    .await;
    assert!(
        matches!(
            in_sandbox,
            ExecApprovalRequirement::Skip {
                bypass_sandbox: false,
                ..
            }
        ),
        "{in_sandbox:?}"
    );
    // Leaving the sandbox is no rule's matter: Codex asks, as for a command without rules.
    let leaving = requirement(
        &allowed,
        &words,
        AskForApproval::OnRequest,
        PermissionProfile::workspace_write(),
        SandboxPermissions::RequireEscalated,
    )
    .await;
    assert!(
        matches!(leaving, ExecApprovalRequirement::NeedsApproval { .. }),
        "{leaving:?}"
    );
}
