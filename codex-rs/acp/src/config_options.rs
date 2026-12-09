// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Session modes and configuration options: what a session offers, what it has selected, and
//! the settings update a selection turns into.
//!
//! A mode is a permission setup: a permission profile, when approval is asked, and who
//! reviews it. The same four modes are offered as ACP `modes` and as the config option of
//! category `mode`, and both always show the same selection.

use crate::jsonrpc::RpcError;
use agent_client_protocol_schema::v1 as acp;
use codex_app_server_protocol::ApprovalsReviewer;
use codex_app_server_protocol::AskForApproval;
use codex_app_server_protocol::Model;
use codex_app_server_protocol::SandboxPolicy;
use codex_app_server_protocol::ThreadSettingsUpdateParams;
use codex_protocol::config_types::CollaborationMode;
use codex_protocol::config_types::ModeKind;
use codex_protocol::config_types::Settings;
use codex_protocol::models::BUILT_IN_PERMISSION_PROFILE_DANGER_FULL_ACCESS;
use codex_protocol::models::BUILT_IN_PERMISSION_PROFILE_READ_ONLY;
use codex_protocol::models::BUILT_IN_PERMISSION_PROFILE_WORKSPACE;
use codex_protocol::openai_models::ReasoningEffort;
use std::str::FromStr;

pub(crate) const MODE_READ_ONLY: &str = "read-only";
pub(crate) const MODE_WORKSPACE_WRITE: &str = "workspace-write";
pub(crate) const MODE_AGENT: &str = "agent";
pub(crate) const MODE_FULL_ACCESS: &str = "agent-full-access";

pub(crate) const OPTION_MODE: &str = "mode";
pub(crate) const OPTION_MODEL: &str = "model";
pub(crate) const OPTION_EFFORT: &str = "reasoning_effort";
pub(crate) const OPTION_COLLABORATION: &str = "collaboration_mode";

const COLLABORATION_DEFAULT: &str = "default";
const COLLABORATION_PLAN: &str = "plan";

/// Environment variable naming the mode a new session starts in.
pub(crate) const INITIAL_MODE_ENV: &str = "INITIAL_AGENT_MODE";

struct ModeDef {
    id: &'static str,
    name: &'static str,
    description: &'static str,
}

const MODES: [ModeDef; 4] = [
    ModeDef {
        id: MODE_READ_ONLY,
        name: "Read Only",
        description: "Reads files; asks before editing or running commands.",
    },
    ModeDef {
        id: MODE_WORKSPACE_WRITE,
        name: "Workspace",
        description: "Edits and runs commands in the workspace; asks you before going beyond it.",
    },
    ModeDef {
        id: MODE_AGENT,
        name: "Agent",
        description: "Works in the workspace; requests beyond it are reviewed automatically.",
    },
    ModeDef {
        id: MODE_FULL_ACCESS,
        name: "Full Access",
        description: "Edits and runs commands anywhere, with network access, without asking.",
    },
];

pub(crate) fn is_mode(id: &str) -> bool {
    MODES.iter().any(|mode| mode.id == id)
}

/// The mode that matches a thread's permission settings most closely.
pub(crate) fn mode_for(
    approval_policy: AskForApproval,
    reviewer: ApprovalsReviewer,
    sandbox: &SandboxPolicy,
) -> &'static str {
    match sandbox {
        SandboxPolicy::ReadOnly { .. } => MODE_READ_ONLY,
        SandboxPolicy::DangerFullAccess | SandboxPolicy::ExternalSandbox { .. }
            if matches!(approval_policy, AskForApproval::Never) =>
        {
            MODE_FULL_ACCESS
        }
        _ if matches!(reviewer, ApprovalsReviewer::AutoReview) => MODE_AGENT,
        _ => MODE_WORKSPACE_WRITE,
    }
}

/// One model on offer, with the reasoning efforts it supports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModelChoice {
    pub id: String,
    pub name: String,
    pub description: String,
    pub efforts: Vec<(String, String)>,
    pub default_effort: String,
}

impl ModelChoice {
    pub(crate) fn from_model(model: &Model) -> Self {
        Self {
            id: model.model.clone(),
            name: model.display_name.clone(),
            description: model.description.clone(),
            efforts: model
                .supported_reasoning_efforts
                .iter()
                .map(|option| {
                    (
                        option.reasoning_effort.as_str().to_string(),
                        option.description.clone(),
                    )
                })
                .collect(),
            default_effort: model.default_reasoning_effort.as_str().to_string(),
        }
    }
}

/// What a session has selected, with the models it can select from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionSettings {
    pub models: Vec<ModelChoice>,
    pub model: String,
    pub effort: Option<String>,
    pub mode: &'static str,
    pub plan: bool,
}

fn non_empty(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_string())
}

impl SessionSettings {
    fn current_model(&self) -> Option<&ModelChoice> {
        self.models.iter().find(|model| model.id == self.model)
    }

    /// The effort in use: the selected one, or the model's default.
    fn current_effort(&self) -> Option<String> {
        self.effort.clone().or_else(|| {
            self.current_model()
                .map(|model| model.default_effort.clone())
        })
    }

    pub(crate) fn mode_state(&self) -> acp::SessionModeState {
        acp::SessionModeState::new(
            acp::SessionModeId::new(self.mode),
            MODES
                .iter()
                .map(|mode| {
                    acp::SessionMode::new(acp::SessionModeId::new(mode.id), mode.name)
                        .description(mode.description)
                })
                .collect(),
        )
    }

    /// Every config option with its current value. The model comes first.
    pub(crate) fn config_options(&self) -> Vec<acp::SessionConfigOption> {
        let select =
            |id: &str, name: &str, current: &str, choices: Vec<acp::SessionConfigSelectOption>| {
                acp::SessionConfigOption::select(
                    acp::SessionConfigId::new(id),
                    name,
                    acp::SessionConfigValueId::new(current),
                    choices,
                )
            };
        let choice = |value: &str, name: &str, description: Option<String>| {
            acp::SessionConfigSelectOption::new(acp::SessionConfigValueId::new(value), name)
                .description(description)
        };

        let mut options = Vec::new();
        let mut models: Vec<acp::SessionConfigSelectOption> = self
            .models
            .iter()
            .map(|model| choice(&model.id, &model.name, non_empty(&model.description)))
            .collect();
        if self.current_model().is_none() && !self.model.is_empty() {
            // A model set in the settings file but absent from the list is still the current
            // value, and a select must list its current value.
            models.insert(0, choice(&self.model, &self.model, None));
        }
        if !models.is_empty() {
            options.push(
                select(OPTION_MODEL, "Model", &self.model, models)
                    .category(acp::SessionConfigOptionCategory::Model),
            );
        }

        if let (Some(model), Some(effort)) = (self.current_model(), self.current_effort())
            && !model.efforts.is_empty()
        {
            let mut efforts: Vec<acp::SessionConfigSelectOption> = model
                .efforts
                .iter()
                .map(|(value, description)| choice(value, value, non_empty(description)))
                .collect();
            if !model.efforts.iter().any(|(value, _)| *value == effort) {
                efforts.insert(0, choice(&effort, &effort, None));
            }
            options.push(
                select(OPTION_EFFORT, "Reasoning Effort", &effort, efforts)
                    .category(acp::SessionConfigOptionCategory::ThoughtLevel),
            );
        }

        options.push(
            select(
                OPTION_MODE,
                "Mode",
                self.mode,
                MODES
                    .iter()
                    .map(|mode| choice(mode.id, mode.name, Some(mode.description.to_string())))
                    .collect(),
            )
            .category(acp::SessionConfigOptionCategory::Mode),
        );

        options.push(
            select(
                OPTION_COLLABORATION,
                "Collaboration",
                if self.plan {
                    COLLABORATION_PLAN
                } else {
                    COLLABORATION_DEFAULT
                },
                vec![
                    choice(
                        COLLABORATION_DEFAULT,
                        "Default",
                        Some("Carries the work out.".to_string()),
                    ),
                    choice(
                        COLLABORATION_PLAN,
                        "Plan",
                        Some("Proposes a plan first and changes nothing.".to_string()),
                    ),
                ],
            )
            .category(acp::SessionConfigOptionCategory::Other(
                OPTION_COLLABORATION.to_string(),
            )),
        );
        options
    }

    fn collaboration_mode(&self) -> Result<CollaborationMode, RpcError> {
        Ok(CollaborationMode {
            mode: if self.plan {
                ModeKind::Plan
            } else {
                ModeKind::Default
            },
            settings: Settings {
                model: self.model.clone(),
                reasoning_effort: self.effort.as_deref().map(parse_effort).transpose()?,
                developer_instructions: None,
            },
        })
    }

    /// Selects `value` for the option `config_id`. Returns the settings after the change and
    /// the thread update that applies it; nothing is changed when the value is not on offer.
    pub(crate) fn select(
        &self,
        thread_id: &str,
        config_id: &str,
        value: &str,
    ) -> Result<(Self, ThreadSettingsUpdateParams), RpcError> {
        let mut next = self.clone();
        let mut update = ThreadSettingsUpdateParams {
            thread_id: thread_id.to_string(),
            ..Default::default()
        };
        let unknown =
            || RpcError::invalid_params(format!("`{value}` is not a value of `{config_id}`"));
        match config_id {
            OPTION_MODEL => {
                let model = self
                    .models
                    .iter()
                    .find(|model| model.id == value)
                    .ok_or_else(unknown)?;
                next.model = model.id.clone();
                // An effort the new model lacks falls back to that model's default.
                if let Some(effort) = &self.effort
                    && !model.efforts.iter().any(|(known, _)| known == effort)
                {
                    next.effort = None;
                    update.effort = Some(parse_effort(&model.default_effort)?);
                }
                update.model = Some(next.model.clone());
                if next.plan {
                    // The collaboration mode names its model; keep it in step.
                    update.collaboration_mode = Some(next.collaboration_mode()?);
                }
            }
            OPTION_EFFORT => {
                let offered = self
                    .current_model()
                    .is_some_and(|model| model.efforts.iter().any(|(known, _)| known == value));
                if !offered {
                    return Err(unknown());
                }
                next.effort = Some(value.to_string());
                update.effort = Some(parse_effort(value)?);
                if next.plan {
                    update.collaboration_mode = Some(next.collaboration_mode()?);
                }
            }
            OPTION_MODE => {
                let (mode, profile, approval_policy, reviewer) = match value {
                    MODE_READ_ONLY => (
                        MODE_READ_ONLY,
                        BUILT_IN_PERMISSION_PROFILE_READ_ONLY,
                        AskForApproval::OnRequest,
                        ApprovalsReviewer::User,
                    ),
                    MODE_WORKSPACE_WRITE => (
                        MODE_WORKSPACE_WRITE,
                        BUILT_IN_PERMISSION_PROFILE_WORKSPACE,
                        AskForApproval::OnRequest,
                        ApprovalsReviewer::User,
                    ),
                    MODE_AGENT => (
                        MODE_AGENT,
                        BUILT_IN_PERMISSION_PROFILE_WORKSPACE,
                        AskForApproval::OnRequest,
                        ApprovalsReviewer::AutoReview,
                    ),
                    MODE_FULL_ACCESS => (
                        MODE_FULL_ACCESS,
                        BUILT_IN_PERMISSION_PROFILE_DANGER_FULL_ACCESS,
                        AskForApproval::Never,
                        ApprovalsReviewer::User,
                    ),
                    _ => return Err(unknown()),
                };
                next.mode = mode;
                update.permissions = Some(profile.to_string());
                update.approval_policy = Some(approval_policy);
                update.approvals_reviewer = Some(reviewer);
            }
            OPTION_COLLABORATION => {
                next.plan = match value {
                    COLLABORATION_PLAN => true,
                    COLLABORATION_DEFAULT => false,
                    _ => return Err(unknown()),
                };
                update.collaboration_mode = Some(next.collaboration_mode()?);
            }
            _ => {
                return Err(RpcError::invalid_params(format!(
                    "unknown config option `{config_id}`"
                )));
            }
        }
        Ok((next, update))
    }
}

fn parse_effort(value: &str) -> Result<ReasoningEffort, RpcError> {
    ReasoningEffort::from_str(value)
        .map_err(|err: String| RpcError::new(crate::jsonrpc::INVALID_PARAMS, err))
}

#[cfg(test)]
#[path = "config_options_tests.rs"]
mod tests;
