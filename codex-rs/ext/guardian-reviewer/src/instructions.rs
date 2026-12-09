//! Assembles reviewer policy instructions from captured configuration and model messages.
//! The host supplies guidance for the retrieval tools it installs.

use codex_context_fragments::ContextualUserFragment;
use codex_prompts::GuardianPolicyInstructions;
use codex_protocol::TranscriptFormat;

use crate::guardian_output_contract_prompt;

/// Default instructions used by the host's typed conversation-history fragment.
pub const GUARDIAN_CONVERSATION_HISTORY_PROMPT: &str = codex_prompt_texts::text!(
    "ext/guardian-reviewer/instructions/guardian_conversation_history_prompt.md"
);

/// Reminder supplied through the host's typed fragment on subsequent reviews.
pub fn guardian_followup_review_reminder(deny_threshold_basis_points: Option<u16>) -> String {
    let decision = if deny_threshold_basis_points.is_some() {
        "treat the action as allowed"
    } else {
        r#"set outcome to "allow""#
    };
    format!(
        codex_prompt_texts::text!(
            "ext/guardian-reviewer/instructions/guardian_followup_review_reminder.md"
        ),
        decision = decision
    )
}

/// Composes the shared reviewer policy and optional retrieval guidance.
pub fn reviewer_instructions(
    transcript_format: TranscriptFormat,
    tenant_policy_config: &str,
    extra_policy: Option<&str>,
    policy_template: &str,
    deny_threshold_basis_points: Option<u16>,
    retrieval_guidance: Option<&str>,
) -> String {
    let extra_policy = extra_policy.unwrap_or_default();
    let mut instructions = GuardianPolicyInstructions::new(
        transcript_format,
        tenant_policy_config,
        extra_policy,
        policy_template,
        &guardian_output_contract_prompt(deny_threshold_basis_points),
    )
    .render()
    .into_text()
    .unwrap_or_default();
    if let Some(guidance) = retrieval_guidance {
        instructions.push('\n');
        instructions.push_str(guidance);
    }
    instructions
}
