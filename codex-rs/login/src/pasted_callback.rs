// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! A sign-in callback address pasted by the user instead of reaching the local callback server.
//!
//! When the browser runs on another computer than jjcn, the provider sends it to
//! `http://127.0.0.1:<port>/auth/callback?code=...&state=...`, which does not load there. The user
//! copies that address and pastes it into jjcn; this module turns the pasted text into the
//! callback the local server would have received, and checks it first so that a wrong paste can be
//! answered with a clear message while the sign-in attempt stays open for another try.

use std::fmt;
use std::io;

use tokio::sync::mpsc;
use tokio::sync::oneshot;
use url::Url;

use crate::callback_params::LIFE_SCIENCES_OAUTH_STATE_SUFFIX;
use crate::oauth::CallbackError;
use crate::oauth::CallbackParameters;

pub(crate) const CALLBACK_PATH: &str = "/auth/callback";

/// Why a pasted callback address did not sign the user in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PastedCallbackError {
    /// The text is not a sign-in callback address (another page's address, or garbage).
    NotACallbackUrl,
    /// The address belongs to another sign-in attempt.
    StateMismatch,
    /// The provider answered with an error instead of a code.
    Provider {
        error_code: String,
        description: Option<String>,
    },
    /// The address has the right state but no authorization code.
    MissingCode,
    /// The sign-in attempt this address was meant for is no longer running.
    LoginEnded,
    /// The address was accepted, but finishing the sign-in failed; the attempt has ended.
    Failed(String),
}

impl PastedCallbackError {
    /// Whether the sign-in attempt is still open, so that the user can paste another address.
    pub fn can_retry(&self) -> bool {
        !matches!(self, Self::LoginEnded | Self::Failed(_))
    }
}

impl fmt::Display for PastedCallbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotACallbackUrl => f.write_str(
                "That is not the address the browser ended on. After signing in, copy the whole \
                 address from the browser's address bar: it contains /auth/callback?code=",
            ),
            Self::StateMismatch => f.write_str(
                "That address belongs to another sign-in attempt. Open the sign-in link shown \
                 here, sign in, and paste the address the browser ends on.",
            ),
            Self::Provider {
                error_code,
                description,
            } => {
                let message =
                    crate::server::oauth_callback_error_message(error_code, description.as_deref());
                let separator = if message.ends_with('.') { " " } else { ". " };
                write!(
                    f,
                    "{message}{separator}Open the sign-in link again to retry."
                )
            }
            Self::MissingCode => f.write_str(
                "That address has no authorization code. Copy the whole address, including \
                 everything after the question mark.",
            ),
            Self::LoginEnded => f.write_str("This sign-in attempt has already ended."),
            Self::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for PastedCallbackError {}

/// Checks a pasted callback address against the attempt's state and returns the request target
/// (`/auth/callback?<query>`) the local callback server would have received.
///
/// Accepted forms: the full address, the address without its scheme and host
/// (`/auth/callback?...`), or only its query (`code=...&state=...`, with or without the leading
/// `?`). Whitespace, quotes and angle brackets around the text are ignored.
pub(crate) fn pasted_callback_target(
    input: &str,
    expected_state: &str,
) -> Result<String, PastedCallbackError> {
    let text = input
        .trim()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '<' || c == '>')
        .trim();
    if text.is_empty() {
        return Err(PastedCallbackError::NotACallbackUrl);
    }
    let url = if text.contains("://") {
        Url::parse(text)
    } else if text.starts_with('/') {
        Url::parse(&format!("http://localhost{text}"))
    } else {
        let query = text.strip_prefix('?').unwrap_or(text);
        Url::parse(&format!("http://localhost{CALLBACK_PATH}?{query}"))
    }
    .map_err(|_| PastedCallbackError::NotACallbackUrl)?;
    if url.path() != CALLBACK_PATH {
        return Err(PastedCallbackError::NotACallbackUrl);
    }

    let mut params = CallbackParameters::from_url(&url);
    if params.code.is_none() && params.state.is_none() && params.error.is_none() {
        return Err(PastedCallbackError::NotACallbackUrl);
    }
    // ChatGPT may append onboarding metadata to the otherwise exact callback state.
    if let Some(callback_state) = params.state.as_mut()
        && callback_state.strip_suffix(LIFE_SCIENCES_OAUTH_STATE_SUFFIX) == Some(expected_state)
    {
        callback_state.truncate(expected_state.len());
    }
    match params.validate(expected_state) {
        Ok(_) => {}
        Err(CallbackError::StateMismatch) => return Err(PastedCallbackError::StateMismatch),
        Err(CallbackError::Provider { code, description }) => {
            return Err(PastedCallbackError::Provider {
                error_code: code.to_string(),
                description: description.map(str::to_string),
            });
        }
        Err(CallbackError::MissingCode) => return Err(PastedCallbackError::MissingCode),
    }
    Ok(format!(
        "{CALLBACK_PATH}?{}",
        url.query().unwrap_or_default()
    ))
}

pub(crate) type PastedCallbackReply = oneshot::Sender<Result<(), PastedCallbackError>>;

/// Hands pasted callback addresses to a running login server.
#[derive(Clone, Debug)]
pub struct CallbackPaster {
    sender: mpsc::Sender<(String, PastedCallbackReply)>,
}

impl CallbackPaster {
    pub(crate) fn new(sender: mpsc::Sender<(String, PastedCallbackReply)>) -> Self {
        Self { sender }
    }

    /// Finishes the sign-in from a pasted callback address, as if the callback had reached the
    /// local server. `Ok` means the login is stored. An error that [`can_retry`] leaves the
    /// attempt open for another paste or for the real callback.
    ///
    /// [`can_retry`]: PastedCallbackError::can_retry
    pub async fn submit(&self, input: &str) -> Result<(), PastedCallbackError> {
        let (reply, response) = oneshot::channel();
        self.sender
            .send((input.to_string(), reply))
            .await
            .map_err(|_| PastedCallbackError::LoginEnded)?;
        response
            .await
            .unwrap_or(Err(PastedCallbackError::LoginEnded))
    }
}

pub(crate) fn failed(error: &io::Error) -> PastedCallbackError {
    PastedCallbackError::Failed(error.to_string())
}

#[cfg(test)]
#[path = "pasted_callback_tests.rs"]
mod tests;
