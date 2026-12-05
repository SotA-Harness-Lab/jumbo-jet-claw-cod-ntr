// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: name the proxy variables that are set, never their values

use std::collections::HashSet;

const PROXY_ENV_VARS: &[&str] = &[
    "HTTP_PROXY",
    "http_proxy",
    "HTTPS_PROXY",
    "https_proxy",
    "ALL_PROXY",
    "all_proxy",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeedbackDiagnostics {
    diagnostics: Vec<FeedbackDiagnostic>,
}

/// One finding about the environment, with the names it rests on.
///
/// Values are left out: a proxy URL can carry a user name and password.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackDiagnostic {
    pub headline: String,
    pub details: Vec<String>,
}

impl FeedbackDiagnostics {
    pub fn collect_from_env() -> Self {
        Self::collect_from_names(std::env::vars_os().filter_map(|(key, _)| key.into_string().ok()))
    }

    fn collect_from_names<I, K>(names: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<String>,
    {
        let set = names.into_iter().map(Into::into).collect::<HashSet<_>>();
        let mut diagnostics = Vec::new();

        let proxy_details = PROXY_ENV_VARS
            .iter()
            .filter(|key| set.contains(**key))
            .map(|key| (*key).to_string())
            .collect::<Vec<_>>();
        if !proxy_details.is_empty() {
            diagnostics.push(FeedbackDiagnostic {
                headline: "Proxy environment variables are set and may affect connectivity."
                    .to_string(),
                details: proxy_details,
            });
        }

        Self { diagnostics }
    }

    pub fn is_empty(&self) -> bool {
        self.diagnostics.is_empty()
    }

    pub fn diagnostics(&self) -> &[FeedbackDiagnostic] {
        &self.diagnostics
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::FeedbackDiagnostic;
    use super::FeedbackDiagnostics;

    #[test]
    fn collect_from_names_lists_set_proxy_variables_in_a_fixed_order() {
        let diagnostics = FeedbackDiagnostics::collect_from_names([
            "HTTPS_PROXY",
            "PATH",
            "http_proxy",
            "all_proxy",
        ]);

        assert_eq!(
            diagnostics,
            FeedbackDiagnostics {
                diagnostics: vec![FeedbackDiagnostic {
                    headline: "Proxy environment variables are set and may affect connectivity."
                        .to_string(),
                    details: vec![
                        "http_proxy".to_string(),
                        "HTTPS_PROXY".to_string(),
                        "all_proxy".to_string(),
                    ],
                }],
            }
        );
    }

    #[test]
    fn collect_from_names_ignores_unrelated_variables() {
        let diagnostics = FeedbackDiagnostics::collect_from_names(["PATH", "HOME"]);
        assert_eq!(diagnostics, FeedbackDiagnostics::default());
        assert!(diagnostics.is_empty());
    }
}
