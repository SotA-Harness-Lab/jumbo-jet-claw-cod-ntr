// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: the review summary types live in this crate

//! Describes how one Guardian review ended and which reviewer session served it.
//! The summary carries the attempt count across retries and supplies the tags of the
//! Guardian review metrics.

use codex_protocol::protocol::GuardianAssessmentOutcome;
use codex_protocol::protocol::GuardianRiskLevel;
use codex_protocol::protocol::GuardianUserAuthorization;
use codex_protocol::protocol::TokenUsage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardianReviewDecision {
    Approved,
    Denied,
    Aborted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardianReviewTerminalStatus {
    Approved,
    Denied,
    Aborted,
    TimedOut,
    FailedClosed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardianReviewFailureReason {
    StaleAuthorization,
    Timeout,
    Cancelled,
    PromptBuildError,
    SessionError,
    ParseError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardianReviewSessionKind {
    TrunkNew,
    TrunkReused,
    EphemeralForked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardianApprovalRequestSource {
    /// Approval requested directly by the main Codex turn.
    MainTurn,
    /// Approval requested by a delegated subagent and routed through the parent
    /// session for guardian review.
    DelegatedSubagent,
}

/// The kind of action a review covered, as the review metrics tag it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuardianReviewedAction {
    NativeToolCall,
    UnifiedExec,
    WriteStdin,
    ApplyPatch,
    NetworkAccess,
    McpToolCall { server: String, tool_name: String },
    RequestPermissions,
}

#[derive(Debug)]
pub struct GuardianReviewSummary {
    pub guardian_context_mode: Option<&'static str>,
    /// Local completion time of the final attempt's accepted assessment, before feedback and cleanup.
    pub verdict_validated_at: Option<std::time::Instant>,
    pub decision: GuardianReviewDecision,
    pub terminal_status: GuardianReviewTerminalStatus,
    pub failure_reason: Option<GuardianReviewFailureReason>,
    pub attempt_count: i64,
    /// An allow was validated against changed parent/root authorization or review context.
    /// Retained across attempts; this does not identify the cause of a later cancellation.
    pub context_changed: bool,
    pub risk_level: Option<GuardianRiskLevel>,
    pub user_authorization: Option<GuardianUserAuthorization>,
    pub outcome: Option<GuardianAssessmentOutcome>,
    pub guardian_thread_id: Option<String>,
    pub guardian_session_kind: Option<GuardianReviewSessionKind>,
    pub guardian_model: Option<String>,
    pub guardian_reasoning_effort: Option<String>,
    pub guardian_default_review_model_id: Option<String>,
    pub guardian_catalog_contains_auto_review: Option<bool>,
    pub guardian_review_model_overridden: Option<bool>,
    pub guardian_review_model_override: Option<String>,
    pub guardian_model_provider_id: Option<String>,
    pub had_prior_review_context: Option<bool>,
    pub reviewed_action_truncated: bool,
    pub token_usage: Option<TokenUsage>,
    pub time_to_first_token_ms: Option<u64>,
}

impl GuardianReviewSummary {
    pub fn without_session() -> Self {
        Self {
            guardian_context_mode: None,
            verdict_validated_at: None,
            decision: GuardianReviewDecision::Denied,
            terminal_status: GuardianReviewTerminalStatus::FailedClosed,
            failure_reason: None,
            attempt_count: 1,
            context_changed: false,
            risk_level: None,
            user_authorization: None,
            outcome: None,
            guardian_thread_id: None,
            guardian_session_kind: None,
            guardian_model: None,
            guardian_reasoning_effort: None,
            guardian_default_review_model_id: None,
            guardian_catalog_contains_auto_review: None,
            guardian_review_model_overridden: None,
            guardian_review_model_override: None,
            guardian_model_provider_id: None,
            had_prior_review_context: None,
            reviewed_action_truncated: false,
            token_usage: None,
            time_to_first_token_ms: None,
        }
    }

    pub fn from_session(session: GuardianReviewSessionSummary) -> Self {
        Self {
            guardian_thread_id: Some(session.guardian_thread_id),
            guardian_session_kind: Some(session.guardian_session_kind),
            guardian_model: Some(session.guardian_model),
            guardian_reasoning_effort: session.guardian_reasoning_effort,
            guardian_default_review_model_id: Some(session.guardian_default_review_model_id),
            guardian_catalog_contains_auto_review: Some(
                session.guardian_catalog_contains_auto_review,
            ),
            guardian_review_model_overridden: Some(session.guardian_review_model_overridden),
            guardian_review_model_override: session.guardian_review_model_override,
            guardian_model_provider_id: Some(session.guardian_model_provider_id),
            had_prior_review_context: Some(session.had_prior_review_context),
            ..Self::without_session()
        }
    }
}

/// The reviewer session and model selection behind one review attempt.
pub struct GuardianReviewSessionSummary {
    pub guardian_thread_id: String,
    pub guardian_session_kind: GuardianReviewSessionKind,
    pub guardian_model: String,
    pub guardian_reasoning_effort: Option<String>,
    pub guardian_default_review_model_id: String,
    pub guardian_catalog_contains_auto_review: bool,
    pub guardian_review_model_overridden: bool,
    pub guardian_review_model_override: Option<String>,
    pub guardian_model_provider_id: String,
    pub had_prior_review_context: bool,
}
