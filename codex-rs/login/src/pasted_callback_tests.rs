// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! A pasted callback address is checked like a real callback before its code is used.

use pretty_assertions::assert_eq;

use super::*;

const STATE: &str = "expected-state";

fn target(input: &str) -> Result<String, PastedCallbackError> {
    pasted_callback_target(input, STATE)
}

#[test]
fn accepts_the_full_address_and_its_shorter_forms() {
    let expected = Ok("/auth/callback?code=the-code&scope=openid&state=expected-state".to_string());
    for input in [
        "http://127.0.0.1:1455/auth/callback?code=the-code&scope=openid&state=expected-state",
        "  http://localhost:1457/auth/callback?code=the-code&scope=openid&state=expected-state\n",
        "\"http://127.0.0.1:1455/auth/callback?code=the-code&scope=openid&state=expected-state\"",
        "<http://127.0.0.1:1455/auth/callback?code=the-code&scope=openid&state=expected-state>",
        "/auth/callback?code=the-code&scope=openid&state=expected-state",
        "?code=the-code&scope=openid&state=expected-state",
        "code=the-code&scope=openid&state=expected-state",
    ] {
        assert_eq!(target(input), expected, "input {input:?}");
    }
}

#[test]
fn accepts_the_onboarding_suffix_on_the_state() {
    let input = format!(
        "http://127.0.0.1:1455/auth/callback?code=c&state={STATE}{LIFE_SCIENCES_OAUTH_STATE_SUFFIX}"
    );
    assert_eq!(
        target(&input),
        Ok(format!(
            "/auth/callback?code=c&state={STATE}{LIFE_SCIENCES_OAUTH_STATE_SUFFIX}"
        ))
    );
}

#[test]
fn rejects_what_is_not_a_callback_address() {
    for input in [
        "",
        "   \n",
        "hello",
        "https://auth.openai.com/oauth/authorize?client_id=x&state=expected-state",
        "http://127.0.0.1:1455/success?code=c&state=expected-state",
        "http://[::1",
        "scope=openid",
    ] {
        assert_eq!(
            target(input),
            Err(PastedCallbackError::NotACallbackUrl),
            "input {input:?}"
        );
    }
}

#[test]
fn rejects_another_attempts_state_before_looking_at_code_or_error() {
    for input in [
        "http://127.0.0.1:1455/auth/callback?code=c&state=other-state",
        "http://127.0.0.1:1455/auth/callback?code=c",
        "http://127.0.0.1:1455/auth/callback?error=access_denied&state=other-state",
    ] {
        assert_eq!(
            target(input),
            Err(PastedCallbackError::StateMismatch),
            "input {input:?}"
        );
    }
}

#[test]
fn reports_the_providers_error() {
    assert_eq!(
        target(
            "http://127.0.0.1:1455/auth/callback?error=access_denied\
             &error_description=User+cancelled&state=expected-state"
        ),
        Err(PastedCallbackError::Provider {
            error_code: "access_denied".to_string(),
            description: Some("User cancelled".to_string()),
        })
    );
    let error = target("code=c&error=access_denied&state=expected-state").unwrap_err();
    assert_eq!(
        error.to_string(),
        "Sign-in failed: access_denied. Open the sign-in link again to retry."
    );
}

#[test]
fn reports_a_missing_code() {
    assert_eq!(
        target("http://127.0.0.1:1455/auth/callback?code=&state=expected-state"),
        Err(PastedCallbackError::MissingCode)
    );
}

#[test]
fn only_failures_after_the_exchange_end_the_attempt() {
    assert!(PastedCallbackError::NotACallbackUrl.can_retry());
    assert!(PastedCallbackError::StateMismatch.can_retry());
    assert!(PastedCallbackError::MissingCode.can_retry());
    assert!(
        PastedCallbackError::Provider {
            error_code: "access_denied".to_string(),
            description: None,
        }
        .can_retry()
    );
    assert!(!PastedCallbackError::LoginEnded.can_retry());
    assert!(!PastedCallbackError::Failed("token exchange failed".to_string()).can_retry());
}
