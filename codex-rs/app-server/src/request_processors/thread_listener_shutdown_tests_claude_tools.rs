// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::claude_tools::ev_bash_call;
use pretty_assertions::assert_eq;

#[tokio::test]
async fn cancelled_command_approval_reaches_the_current_subscriber() -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    use codex_app_server_protocol::ServerRequest;
    use codex_config::Constrained;
    use codex_core::TurnInputRequest;
    use codex_protocol::config_types::ApprovalsReviewer;
    use codex_protocol::protocol::AskForApproval;

    let server = responses::start_mock_server().await;
    responses::mount_sse_once(
        &server,
        responses::sse(vec![
            responses::ev_response_created("approval"),
            ev_bash_call("pending-command", "git status"),
            responses::ev_completed("approval"),
        ]),
    )
    .await;
    let test = test_codex()
        .with_config(claude_tools_on)
        .with_config(|config| {
            config.permissions.approval_policy =
                Constrained::allow_any(AskForApproval::UnlessTrusted);
            config.approvals_reviewer = ApprovalsReviewer::User;
        })
        .build_with_auto_env(&server)
        .await?;
    let thread_id = test.session_configured.thread_id;
    let (processor, mut messages) = test_processor(&test).await?;
    let thread_state_manager = &processor.thread_state_manager;
    let original = ConnectionId(1);
    let resumed = ConnectionId(2);
    for client in [original, resumed] {
        processor
            .connection_initialized(client, ConnectionCapabilities::default())
            .await;
    }
    processor
        .try_attach_thread_listener(thread_id, test.codex.clone(), vec![original])
        .await;
    test.codex
        .start_or_steer_turn(TurnInputRequest::user_input(vec![UserInput::Text {
            text: "check git status".into(),
            text_elements: Vec::new(),
        }]))
        .await?;
    loop {
        if let OutgoingEnvelope::ToConnection {
            connection_id,
            message:
                OutgoingMessage::Request(ServerRequest::CommandExecutionRequestApproval {
                    params, ..
                }),
            ..
        } = messages.recv().await.context("outgoing channel closed")?
        {
            assert_eq!(connection_id, original);
            assert_eq!(params.item_id, "pending-command");
            break;
        }
    }

    assert!(
        thread_state_manager
            .try_add_connection_to_thread(thread_id, resumed)
            .await
    );
    assert!(
        thread_state_manager
            .unsubscribe_connection_from_thread(thread_id, original)
            .await
    );
    test.codex.submit(Op::Interrupt).await?;

    let recipient = tokio::time::timeout(Duration::from_secs(/*secs*/ 10), async {
        while let Some(message) = messages.recv().await {
            if let OutgoingEnvelope::ToConnection {
                connection_id,
                message: OutgoingMessage::AppServerNotification(notification),
                ..
            } = message
                && let ServerNotification::ItemCompleted(event) = notification.notification
                && event.item.id() == "pending-command"
            {
                return Ok(connection_id);
            }
        }
        anyhow::bail!("missing cancelled command completion")
    })
    .await??;
    assert_eq!(recipient, resumed);
    Ok(())
}
