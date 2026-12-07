// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Upstream's tests of this module, run with Claude Code's tool set on.

use super::*;
use core_test_support::claude_tools::claude_tools_on;
use core_test_support::format_with_current_shell;
use core_test_support::skip_if_host_windows;
use core_test_support::skip_if_no_network;
use core_test_support::skip_if_sandbox;
use core_test_support::skip_if_target_windows;
use pretty_assertions::assert_eq;
use serde_json::json;
use test_case::test_case;

#[test_case("experimental_network"; "legacy_requirements")]
#[test_case("network_proxy"; "proxy_requirements")]
#[test_case("permissions.network"; "canonical_requirements")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "requires the trusted Linux proxy bridge"
)]
async fn guardian_network_approval_preserves_action_and_outcome_routing(
    requirements_table: &str,
) -> Result<()> {
    core_test_support::skip_if_claude_compat_off!(Ok(()));
    skip_if_target_windows!(Ok(()), "uses the POSIX/Python network fixture");
    skip_if_host_windows!(Ok(()));
    skip_if_no_network!(Ok(()));
    skip_if_sandbox!(Ok(()));

    let server = start_mock_server().await;
    let origin = server.uri();
    let upstream = wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/guardian-network-probe"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_string("guardian-upstream-reached"),
        )
        .mount_as_scoped(&server)
        .await;
    let test = managed_network_unified_exec_builder(&[])?
        .with_config(claude_tools_on)
        .with_cloud_config_bundle(
            CloudConfigBundleFixture::loader_with_enterprise_requirement(format!(
                "[{requirements_table}]\nenabled = true\nallow_local_binding = true\n"
            )),
        )
        .build_with_remote_and_local_env(&server)
        .await?;
    assert!(test.config.managed_network_requirements_enabled());
    assert!(test.config.permissions.network.is_some());
    assert!(test.session_configured.network_proxy.is_some());
    let local_cwd = test.cwd.path().abs();
    let first_call_id = "guardian-network-approved";
    let second_call_id = "guardian-network-denied";
    // NO_PROXY includes loopback. Send the absolute URL to the managed proxy explicitly
    // so both requests require Guardian's decision before the origin can see them.
    let command = format!(
        "python3 -c \"import http.client, os, urllib.parse; \
         proxy = urllib.parse.urlsplit(os.environ['HTTP_PROXY']); \
         conn = http.client.HTTPConnection(proxy.hostname, proxy.port); \
         conn.request('GET', '{origin}/guardian-network-probe'); \
         r = conn.getresponse(); \
         print('%d:%s' % (r.status, r.read().decode())); \
         raise SystemExit(r.status != 200)\""
    );
    let mut fetch_args = network_exec_args(&command);
    fetch_args["environment_id"] = json!(LOCAL_ENVIRONMENT_ID);
    let expected_command = format_with_current_shell(&command);
    let denial = "The destination is outside the approved test boundary.";
    let mut actions = Vec::new();
    let mut outputs = Vec::new();
    for (prompt, call_id, outcome, rationale) in [
        (
            "approve the network request",
            first_call_id,
            "allow",
            "The test request is safe.",
        ),
        ("deny the network request", second_call_id, "deny", denial),
    ] {
        mount_sse_once_match(
            &server,
            move |request: &wiremock::Request| {
                !is_guardian_request(request)
                    && request_body_contains(request, prompt)
                    && !request_body_contains(request, call_id)
            },
            sse(vec![
                ev_function_call(call_id, "Bash", &serde_json::to_string(&fetch_args)?),
                ev_completed(&format!("{call_id}-start")),
            ]),
        )
        .await;
        let guardian = mount_sse_once_match(
            &server,
            move |request: &wiremock::Request| guardian_request_is_for(request, call_id),
            sse(vec![
                ev_assistant_message(
                    &format!("{call_id}-decision"),
                    &json!({
                        "risk_level": if outcome == "allow" { "low" } else { "high" },
                        "user_authorization": if outcome == "allow" { "high" } else { "low" },
                        "outcome": outcome,
                        "rationale": rationale,
                    })
                    .to_string(),
                ),
                ev_completed(&format!("{call_id}-guardian")),
            ]),
        )
        .await;

        // Process startup can outlast the time the Bash call watches its command. Follow the
        // returned session and keep every chunk. Polling drains output before the process exits.
        let (output_tx, output_rx) = std::sync::mpsc::channel();
        let parent = wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/v1/responses"))
            .and(move |request: &wiremock::Request| {
                !is_guardian_request(request) && request_body_contains(request, call_id)
            })
            .respond_with(move |request: &wiremock::Request| {
                let body: Value = serde_json::from_slice(
                    &decoded_request_body(request).expect("decode parent request"),
                )
                .expect("parse parent request");
                let input = body["input"].as_array().expect("parent input");
                let output = input
                    .iter()
                    .rev()
                    .find(|item| item["type"] == "function_call_output")
                    .and_then(|item| item["output"].as_str())
                    .expect("network command or poll output");
                output_tx
                    .send(output.to_string())
                    .expect("save network output");
                let response_id = format!("{call_id}-{}", input.len());
                let event = if let Some(session_id) = running_session_id(output) {
                    ev_function_call(
                        &response_id,
                        "write_stdin",
                        &json!({
                            "session_id": session_id,
                            "chars": "",
                            "yield_time_ms": 1_000,
                        })
                        .to_string(),
                    )
                } else {
                    ev_assistant_message(&response_id, "done")
                };
                sse_response(sse(vec![event, ev_completed(&response_id)]))
            })
            .mount_as_scoped(&server)
            .await;
        submit_managed_network_turn(
            &test,
            prompt,
            vec![local(local_cwd.clone())],
            ApprovalsReviewer::AutoReview,
            AskForApproval::OnRequest,
        )
        .await?;
        wait_for_completion_without_network_prompt(&test).await;
        let chunks = output_rx.try_iter().collect::<Vec<_>>();
        let last = chunks.last().context("expected network output")?;
        if outcome == "allow" {
            assert!(
                last.lines()
                    .any(|line| line == "Process exited with code 0"),
                "approved network command did not exit successfully: {last}"
            );
        }
        outputs.push(
            chunks
                .iter()
                .map(|chunk| {
                    // Tool errors have no header. Strip each exec header before joining stdout.
                    chunk
                        .split_once("\nOutput:\n")
                        .map_or(chunk.as_str(), |(_, body)| body)
                })
                .collect::<String>(),
        );
        actions.extend(guardian_network_actions(&guardian)?);
        // The first allow must reach the origin, and the following denial must not.
        assert_eq!(upstream.received_requests().await.len(), 1);
        drop(parent);
    }

    assert_eq!(actions.len(), 2);
    assert_eq!(
        actions[0],
        json!({
            "host": server.address().ip().to_string(),
            "port": server.address().port(),
            "protocol": "http",
            "target": origin,
            "tool": "network_access",
            "environment_id": LOCAL_ENVIRONMENT_ID,
            "trigger": {
                "callId": first_call_id,
                "command": expected_command,
                "cwd": local_cwd,
                "sandboxPermissions": "use_default",
                "toolName": "Bash",
                "tty": false,
            },
        })
    );
    assert_eq!(
        actions[1]
            .pointer("/trigger/callId")
            .and_then(Value::as_str),
        Some(second_call_id)
    );
    assert_eq!(
        actions[1]
            .pointer("/trigger/command/2")
            .and_then(Value::as_str),
        Some(command.as_str())
    );

    assert!(!outputs[0].contains("rejected"));
    assert!(
        outputs[0]
            .lines()
            .any(|line| line == "200:guardian-upstream-reached"),
        "expected the approved request to receive the origin's response; got: {}",
        outputs[0]
    );
    assert!(outputs[1].contains(denial));
    Ok(())
}

/// `Bash` arguments for a command the call watches for a second: a command that has not
/// ended by then is left running, and the result names the session `write_stdin` reads.
fn network_exec_args(command: &str) -> Value {
    json!({
        "command": command,
        "run_in_background": true,
    })
}

/// The session a tool result leaves running: `Bash` names it in its background notice,
/// `write_stdin` in its header.
fn running_session_id(output: &str) -> Option<i32> {
    output.lines().find_map(|line| {
        line.strip_prefix("Process running with session ID ")
            .or_else(|| {
                line.strip_prefix("Command running in background with ID: ")
                    .and_then(|rest| rest.split_once('.'))
                    .map(|(session_id, _)| session_id)
            })
            .map(|session_id| session_id.trim().parse::<i32>().expect("session id"))
    })
}
