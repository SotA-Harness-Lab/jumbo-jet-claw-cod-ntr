//! Shared root-conversation and host-verified answer sections.
//!
//! Hosts resolve source provenance; preparation applies request limits. Source roles remain
//! line-labeled evidence, not instructions or a change to the delivery role.

use crate::ContextSection;
use crate::SectionContributor;
use crate::SectionError;
use crate::SectionInput;
use crate::SectionScope;
use codex_protocol::models::ContentItem;

/// Authorization state that changes on genuine user input or history resets.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GuardianAuthorizationVersion {
    /// UUID of the loaded root, present only in hosted evidence.
    pub root_runtime_id: Option<[u8; 16]>,
    /// User-message/reset revision, preserved across compaction and internal context.
    pub user_message_revision: u64,
    /// False when required retained answers or root instructions are unavailable.
    pub retained_context_complete: bool,
}

/// Evidence used by a score eligible to cancel a pending review.
#[derive(Debug, Eq, PartialEq)]
pub struct CachedApprovalContext {
    /// Revisions of the thread requesting approval.
    pub user_message_revision: u64,
    pub review_context_revision: u64,
    /// Authorization and review-context revisions, absent when reviewing without a root.
    pub root_versions: Option<(GuardianAuthorizationVersion, u64)>,
}

/// A root conversation message or host notice exposed only to a worker's Guardian reviewers.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum GuardianRootMessage {
    /// Genuine root-user input that can establish or revoke authorization.
    User(String),
    /// Root assistant output that provides untrusted conversational context.
    Assistant(String),
    /// Assistant context with no comparable recorded position relative to user inputs.
    UnorderedAssistant(String),
    /// Role-labeled genuine user answers and their assistant questions, admitted whole in preparation.
    UserInput(String),
    /// Host notice that omitted verified answers cannot establish complete authorization.
    IncompleteVerifiedAnswers,
    /// Host notice that an omitted root instruction cannot be recovered from the parent context.
    IncompleteRootInstructions,
    /// Host notice that some original conversational context is unavailable.
    IncompleteAssistantContext,
    /// Host scope policy for the retained-context projection, absent in legacy mode.
    RetainedContextScope,
    /// Checkpoint instructions whose acceptance order cannot be compared with retained facts.
    LegacyContextScope,
}

impl GuardianRootMessage {
    /// Labels every nonempty line with its original role so content cannot impersonate another role.
    /// Host notices are fixed text, never taken from user or assistant messages.
    pub fn render(self) -> String {
        let (role, text) = match self {
            Self::User(text) => ("user", text),
            Self::Assistant(text) => ("assistant", text),
            Self::UnorderedAssistant(text) => {
                return format!(
                    "Host notice: The following assistant message has no recorded position relative to user inputs.\n{}",
                    Self::Assistant(text).render()
                );
            }
            Self::UserInput(fragment) => return fragment,
            Self::IncompleteVerifiedAnswers => {
                return codex_prompt_texts::text!(
                    "guardian-context/authorization/incomplete_verified_answers.md"
                )
                .to_owned();
            }
            Self::IncompleteRootInstructions => {
                return codex_prompt_texts::text!(
                    "guardian-context/authorization/incomplete_root_instructions.md"
                )
                .to_owned();
            }
            Self::IncompleteAssistantContext => {
                return codex_prompt_texts::text!(
                    "guardian-context/authorization/incomplete_assistant_context.md"
                )
                .to_owned();
            }
            Self::RetainedContextScope => {
                return codex_prompt_texts::text!(
                    "guardian-context/authorization/retained_context_scope.md"
                )
                .to_owned();
            }
            Self::LegacyContextScope => {
                return codex_prompt_texts::text!(
                    "guardian-context/authorization/legacy_context_scope.md"
                )
                .to_owned();
            }
        };
        text.lines()
            .map(|line| {
                if line.is_empty() {
                    "\n".to_owned()
                } else {
                    format!("{role}: {line}\n")
                }
            })
            .collect()
    }
}

/// Root sources before preparation, or rendered evidence ready for composition.
#[derive(Clone, Debug, PartialEq)]
pub enum RootConversationContent {
    Collected(crate::RootConversationInput),
    Prepared(Vec<crate::Budgeted<ContentItem>>),
}

pub(crate) struct RootConversationSection;
pub(crate) struct TrustedUserAnswersSection;
pub(crate) const TRUSTED_ANSWERS_START: &str = ">>> TRUSTED USER ANSWERS START\n";

impl SectionContributor for RootConversationSection {
    fn scope(&self) -> SectionScope {
        SectionScope::Shared
    }

    fn contribute(&self, input: &SectionInput<'_>) -> Result<Option<ContextSection>, SectionError> {
        // For GV3, user messages and verified answers come only from the board.
        if input.history.scope() != crate::HistoryScope::Conversation {
            let Some(messages) = input
                .root_conversation_candidates
                .and_then(crate::RootConversationInput::assistant_excerpt)
            else {
                return Ok(None);
            };
            return Ok(Some(ContextSection::RootConversation {
                content: RootConversationContent::Prepared(root_conversation_items(
                    messages.cloned(),
                )),
            }));
        }
        if let Some(candidates) = input.root_conversation_candidates {
            return Ok(Some(ContextSection::RootConversation {
                content: RootConversationContent::Collected(candidates.clone()),
            }));
        }
        if input.root_conversation.is_empty() {
            return Ok(None);
        }
        Ok(Some(ContextSection::RootConversation {
            content: RootConversationContent::Prepared(root_conversation_items(
                input.root_conversation.iter().cloned(),
            )),
        }))
    }
}

pub(crate) fn root_conversation_items(
    messages: impl IntoIterator<Item = GuardianRootMessage>,
) -> Vec<crate::Budgeted<ContentItem>> {
    let mut items = vec![
        crate::Budgeted::protected(ContentItem::InputText {
            text: ">>> ROOT CONVERSATION START\n".to_owned(),
        }),
        crate::Budgeted::protected(ContentItem::InputText {
            text: codex_prompt_texts::text!(
                "guardian-context/authorization/root_conversation_scope.md"
            )
            .to_owned(),
        }),
    ];
    items.extend(messages.into_iter().map(|message| {
        let protected = match &message {
            GuardianRootMessage::User(_)
            | GuardianRootMessage::Assistant(_)
            | GuardianRootMessage::UnorderedAssistant(_)
            | GuardianRootMessage::UserInput(_) => false,
            GuardianRootMessage::IncompleteVerifiedAnswers
            | GuardianRootMessage::IncompleteRootInstructions
            | GuardianRootMessage::IncompleteAssistantContext
            | GuardianRootMessage::RetainedContextScope
            | GuardianRootMessage::LegacyContextScope => true,
        };
        let verified_answer = matches!(message, GuardianRootMessage::UserInput(_));
        let text = message.render();
        let item = if verified_answer {
            crate::Budgeted::verified_answer(text)
        } else if protected {
            crate::Budgeted::protected(text)
        } else {
            crate::Budgeted::required(text)
        };
        item.map(|text| ContentItem::InputText { text })
    }));
    items.push(crate::Budgeted::protected(ContentItem::InputText {
        text: ">>> ROOT CONVERSATION END\n".to_owned(),
    }));
    items
}

impl SectionContributor for TrustedUserAnswersSection {
    fn scope(&self) -> SectionScope {
        SectionScope::Shared
    }

    fn contribute(&self, input: &SectionInput<'_>) -> Result<Option<ContextSection>, SectionError> {
        if input.trusted_user_answers.is_empty() {
            return Ok(None);
        }
        let mut items = vec![crate::TrustedUserAnswer::from(TRUSTED_ANSWERS_START)];
        items.extend_from_slice(input.trusted_user_answers);
        items.push(">>> TRUSTED USER ANSWERS END\n".into());
        Ok(Some(ContextSection::TrustedUserAnswers { items }))
    }
}
