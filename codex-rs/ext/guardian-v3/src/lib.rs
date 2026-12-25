// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: prompts live in prompts/

//! The main thread owns Guardian's evidence board. The housekeeper routes originals to
//! topic channels. Each live reviewer owns its subscriptions and inbox in memory.
//! Hosts invoke permanent-deletion cleanup only when Guardian V3 is enabled.

#![recursion_limit = "256"]

use codex_message_board::LocalBoard;
use codex_message_board::LocalBoardOptions;
use codex_protocol::SessionId;
use codex_state::SqliteConfig;

mod actor;
mod conversation;
mod persistent;
mod shadow_metrics;
pub use actor::ActorReviewer;
pub use actor::PreparedReviewer;
mod delivery;
mod evidence;
mod feedback;
mod host;
mod housekeeper;
mod housekeeper_sampler;
mod housekeeper_transport;
mod inbox;
pub use host::install;
pub use host::install_shadow;
pub use host::route_pending_history;
mod retrieval_tools;
mod sampling;
mod subscription_tools;
pub use evidence::EvidenceCursor;
pub use evidence::EvidenceId;
pub use evidence::EvidenceSnapshot;
pub use evidence::OriginalEvidence;
pub use feedback::feedback_board;
pub use housekeeper::Housekeeper;
pub use inbox::LiveDelivery;
pub use retrieval_tools::LiveRetrievalBinding;
pub use retrieval_tools::install_retrieval_tools;

const TRUNCATION_MARKER: &str = "…[truncated]…";

/// Configures when the reviewer looks for more evidence while retaining board and authority rules.
pub fn board_retrieval(instructions: Option<&str>) -> codex_core::guardian_review::ReviewRetrieval {
    codex_core::guardian_review::ReviewRetrieval::Extension(board_instructions(instructions).into())
}

fn board_instructions(instructions: Option<&str>) -> String {
    let strategy = instructions
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(codex_prompt_texts::text!(
            "ext/guardian-v3/lib/board_retrieval_strategy.md"
        ));
    let review_rules = codex_prompt_texts::text!("ext/guardian-v3/lib/board_rules.md");
    format!("{strategy} {review_rules}")
}

const GUARDIAN_BOARD_NAMESPACE: &str = "guardian";

/// Storage selected by the Guardian consumer for setup, opening and cleanup.
pub fn local_board_options() -> LocalBoardOptions {
    LocalBoardOptions {
        storage_namespace: GUARDIAN_BOARD_NAMESPACE.into(),
    }
}

/// Selects the owning main thread's board. The housekeeper uses a read-write connection
/// and reviewers use read-only connections. Cleanup uses the same namespace and root identity.
pub fn local_board(sqlite: SqliteConfig, root: SessionId) -> LocalBoard {
    LocalBoard::new(sqlite, root).with_options(local_board_options())
}

/// Permanently deletes evidence boards owned by these main threads.
/// Hosts invoke this only when Guardian V3 is enabled.
pub async fn delete_local_boards(
    sqlite: &SqliteConfig,
    roots: &[SessionId],
) -> codex_protocol::error::Result<()> {
    codex_message_board::LocalAgentMessageBoard::delete_boards(
        sqlite,
        &local_board_options(),
        roots,
    )
    .await
}
