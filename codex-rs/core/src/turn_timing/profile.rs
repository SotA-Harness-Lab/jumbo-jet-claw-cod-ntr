// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: keep the turn profile types beside the turn timing state

//! Turn profile and critical-path facts for one finalized turn.
//! Missing capture never becomes a zero-duration measurement.

/// Phase totals and request counters for one finalized turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TurnProfile {
    pub(crate) critical_path: TurnCriticalPath,
    pub(crate) before_first_sampling_ms: u64,
    pub(crate) sampling_ms: u64,
    pub(crate) compaction_ms: u64,
    pub(crate) between_sampling_overhead_ms: u64,
    pub(crate) tool_blocking_ms: u64,
    pub(crate) after_last_sampling_ms: u64,
    pub(crate) sampling_request_count: u32,
    pub(crate) sampling_retry_count: u32,
    pub(crate) tools_change_count: u32,
}

/// Capture coverage for one finalized turn, independent of its completion status.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum TurnCriticalPath {
    #[default]
    Disabled,
    Incomplete,
    Complete(TurnCriticalPathDurations),
}

impl TurnCriticalPath {
    pub(crate) fn status(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Incomplete => "incomplete",
            Self::Complete(_) => "complete",
        }
    }

    pub(crate) fn durations(&self) -> Option<&TurnCriticalPathDurations> {
        match self {
            Self::Complete(durations) => Some(durations),
            Self::Disabled | Self::Incomplete => None,
        }
    }
}

/// Category totals over the server turn interval, truncated to milliseconds.
/// Inference is the compatibility total of sampling and compaction, not another leaf.
/// Independent truncation can leave the seven leaf categories up to six milliseconds
/// below duration_ms, and sampling_ms + compaction_ms up to one below inference_ms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TurnCriticalPathDurations {
    pub(crate) duration_ms: u64,
    pub(crate) inference_ms: u64,
    pub(crate) sampling_ms: u64,
    pub(crate) compaction_ms: u64,
    pub(crate) auto_review_ms: u64,
    /// Portion of auto_review_ms outside observed Guardian turn execution; not additive.
    pub(crate) auto_review_overhead_ms: Option<u64>,
    pub(crate) user_wait_ms: u64,
    pub(crate) tools_ms: u64,
    pub(crate) overhead_ms: u64,
    pub(crate) unknown_ms: u64,
}
