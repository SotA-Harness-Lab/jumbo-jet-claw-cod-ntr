// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: carry no vendor telemetry

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::RwLock;

use serde_json::Map;
use serde_json::Value;

use crate::responses_metadata::AGENT_NAME_KEY;
use crate::responses_metadata::AUTO_REVIEW_ENABLED_KEY;
use crate::responses_metadata::CLIENT_SESSION_VIRTUAL_HEADER;
use crate::responses_metadata::CodexResponsesMetadata;
use crate::responses_metadata::CodexResponsesRequestKind;
use crate::responses_metadata::MAX_EXTRA_METADATA_VALUE_BYTES;
use crate::responses_metadata::NODE_REPL_AUTO_REVIEW_REQUIRED_KEY;
use crate::responses_metadata::NODE_REPL_DISABLED_KEY;
use crate::responses_metadata::PARENT_TURN_ID_KEY;
use crate::responses_metadata::ROOT_TURN_ID_KEY;
use crate::responses_metadata::SESSION_ID_KEY;
use crate::responses_metadata::THREAD_ID_KEY;
use crate::responses_metadata::TURN_ID_KEY;
use crate::responses_metadata::filter_extra_metadata;
use crate::responses_metadata::subagent_header_value;
use crate::responses_metadata::subagent_metadata_kind;
use crate::sandbox_tags::SandboxTags;
use crate::session::step_settings::ResolvedStepSettings;
use codex_file_system::WindowsSandboxSelection;
use codex_protocol::AgentPath;
use codex_protocol::ThreadId;
use codex_protocol::models::PermissionProfile;
use codex_protocol::openai_models::ModelInfo;
use codex_protocol::protocol::SessionSource;
use codex_protocol::turn_input::ResponsesApiClientMetadataUpdate;
use codex_utils_absolute_path::AbsolutePathBuf;

mod sampling_lineage;
pub(crate) use sampling_lineage::PendingReports;
pub(crate) use sampling_lineage::SampleResult;
pub(crate) use sampling_lineage::supported_response_id;

// Client-supplied keys that route a call inside the Codex Apps and search MCP servers.
const MCP_SERVER_TURN_METADATA_KEYS: &[&str] =
    &["mcp_request_meta", "selected_connector_ids", "link_id"];

fn is_targeted_continuation(value: &str) -> bool {
    serde_json::from_str::<Value>(value).is_ok_and(|value| value.get("review_target").is_some())
}

/// Captured review flags shared by Responses and MCP requests.
pub(crate) struct ExecutionMetadata {
    pub(crate) node_repl_disabled: bool,
    pub(crate) auto_review_enabled: bool,
    pub(crate) node_repl_auto_review_required: bool,
}

impl ExecutionMetadata {
    pub(crate) fn from_settings(settings: &ResolvedStepSettings) -> Self {
        Self {
            node_repl_disabled: settings.model_info.node_repl_disabled,
            auto_review_enabled: crate::guardian::routes_approval_policy_to_guardian(
                settings.approval_policy(),
                settings.approvals_reviewer(),
            ),
            node_repl_auto_review_required: settings.model_info.computer_use_review_required(),
        }
    }

    /// Records the flags the service routes on.
    pub(crate) fn apply_to(&self, metadata: &mut CodexResponsesMetadata) {
        metadata.auto_review_enabled = Some(self.auto_review_enabled);
        metadata.node_repl_auto_review_required = Some(self.node_repl_auto_review_required);
        metadata.node_repl_disabled = Some(self.node_repl_disabled);
    }
}

pub fn detached_memory_responses_metadata(
    session_id: String,
    thread_id: String,
    window_id: String,
    session_source: &SessionSource,
) -> CodexResponsesMetadata {
    let turn_id = uuid::Uuid::now_v7().to_string();
    CodexResponsesMetadata {
        turn_id: Some(turn_id.clone()),
        root_turn_id: Some(turn_id),
        request_kind: Some(CodexResponsesRequestKind::Memory),
        subagent_header: subagent_header_value(session_source),
        ..CodexResponsesMetadata::new(session_id, thread_id, window_id)
    }
}

#[derive(Debug)]
pub(crate) struct TurnMetadataState {
    pub(crate) sampling: sampling_lineage::SamplingLineage,
    session_id: String,
    thread_id: String,
    pub(crate) agent_name: String,
    forked_from_thread_id: Option<ThreadId>,
    parent_thread_id: Option<ThreadId>,
    parent_turn_id: OnceLock<String>,
    initiating_agent_path: OnceLock<AgentPath>,
    root_turn_id: OnceLock<String>,
    subagent_header: Option<String>,
    subagent_kind: Option<String>,
    turn_trigger: OnceLock<String>,
    client_session: OnceLock<String>,
    turn_id: String,
    pub(crate) turn_model: String,
    // TODO(anp): Derive this cached tag from TurnEnvironment::sandbox_context
    // so metadata reflects the selected environment's backend.
    pub(crate) sandbox_tags: SandboxTags,
    auto_review_enabled: bool,
    node_repl_auto_review_required: bool,
    node_repl_disabled: bool,
    responses_api_metadata: RwLock<BTreeMap<String, String>>,
    responsesapi_client_metadata: RwLock<BTreeMap<String, String>>,
}

impl TurnMetadataState {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        session_id: String,
        thread_id: String,
        forked_from_thread_id: Option<ThreadId>,
        parent_thread_id: Option<ThreadId>,
        session_source: &SessionSource,
        turn_id: String,
        cwd: AbsolutePathBuf,
        permission_profile: &PermissionProfile,
        windows_sandbox_selection: impl Into<WindowsSandboxSelection>,
        enforce_managed_network: bool,
        auto_review_enabled: bool,
        model_info: &ModelInfo,
    ) -> Self {
        let sandbox_tags = SandboxTags::new(
            permission_profile,
            cwd.as_path(),
            windows_sandbox_selection.into(),
            enforce_managed_network,
        );
        let agent_name = session_source
            .get_agent_path()
            .unwrap_or_else(AgentPath::root)
            .to_string();
        Self {
            session_id,
            thread_id,
            agent_name,
            forked_from_thread_id,
            parent_thread_id,
            parent_turn_id: OnceLock::new(),
            initiating_agent_path: OnceLock::new(),
            root_turn_id: OnceLock::new(),
            subagent_header: subagent_header_value(session_source),
            subagent_kind: subagent_metadata_kind(session_source),
            turn_trigger: OnceLock::new(),
            client_session: OnceLock::new(),
            turn_id,
            turn_model: model_info.slug.clone(),
            sandbox_tags,
            auto_review_enabled,
            node_repl_auto_review_required: model_info.computer_use_review_required(),
            node_repl_disabled: model_info.node_repl_disabled,
            sampling: Default::default(),
            responses_api_metadata: RwLock::new(BTreeMap::new()),
            responsesapi_client_metadata: RwLock::new(BTreeMap::new()),
        }
    }

    /// Turn metadata sent to the MCP server of an MCP hook handler: what any MCP server gets,
    /// and the session, thread and turn the hook fired in.
    pub(crate) fn current_meta_value_for_mcp_hook(&self, execution: ExecutionMetadata) -> Value {
        let mut metadata = self.current_meta_value_for_mcp_server(execution);
        if let Value::Object(metadata) = &mut metadata {
            for (key, value) in [
                (SESSION_ID_KEY, &self.session_id),
                (THREAD_ID_KEY, &self.thread_id),
                (TURN_ID_KEY, &self.turn_id),
            ] {
                metadata.insert(key.to_string(), Value::String(value.clone()));
            }
        }
        metadata
    }

    /// Turn metadata sent to MCP servers: the client-supplied keys that route a call, and the
    /// review flags a Node REPL server acts on (it asks for strict review when
    /// `node_repl_auto_review_required` is set).
    pub(crate) fn current_meta_value_for_mcp_server(&self, execution: ExecutionMetadata) -> Value {
        let extra = self.mcp_metadata_template().extra;
        let mut metadata = MCP_SERVER_TURN_METADATA_KEYS
            .iter()
            .filter_map(|key| {
                extra
                    .get(*key)
                    .map(|value| ((*key).to_string(), Value::String(value.clone())))
            })
            .collect::<Map<String, Value>>();
        for (key, value) in [
            (AUTO_REVIEW_ENABLED_KEY, execution.auto_review_enabled),
            (
                NODE_REPL_AUTO_REVIEW_REQUIRED_KEY,
                execution.node_repl_auto_review_required,
            ),
            (NODE_REPL_DISABLED_KEY, execution.node_repl_disabled),
        ] {
            metadata.insert(key.to_string(), Value::Bool(value));
        }
        Value::Object(metadata)
    }

    pub(crate) fn current_meta_value_for_extension_request(
        &self,
        execution: ExecutionMetadata,
    ) -> Option<Value> {
        // Native extensions need configured Responses metadata for request attribution,
        // which the MCP template omits for external servers.
        self.tool_request_metadata(self.responses_metadata_template(), &execution)
            .map(Value::Object)
    }

    fn tool_request_metadata(
        &self,
        mut responses_metadata: CodexResponsesMetadata,
        execution: &ExecutionMetadata,
    ) -> Option<Map<String, Value>> {
        if responses_metadata
            .extra
            .get("misalignment_override")
            .is_some_and(|value| is_targeted_continuation(value))
        {
            // A review target is for Responses admission, not external tools or hooks.
            responses_metadata.extra.remove("misalignment_override");
        }
        execution.apply_to(&mut responses_metadata);
        // Never serialize harness-owned tool inventory for tool requests.
        responses_metadata.tool_namespaces_info = None;
        let Value::Object(mut metadata) = responses_metadata.turn_metadata_value()? else {
            return None;
        };
        metadata.remove(AGENT_NAME_KEY);
        metadata.remove(PARENT_TURN_ID_KEY);
        metadata.remove(ROOT_TURN_ID_KEY);
        Some(metadata)
    }

    pub(crate) fn to_responses_metadata(
        &self,
        window_id: String,
        request_kind: CodexResponsesRequestKind,
    ) -> CodexResponsesMetadata {
        let mut metadata = self.responses_metadata_template();
        if matches!(request_kind, CodexResponsesRequestKind::Compaction(_))
            && metadata
                .extra
                .get("misalignment_override")
                .is_some_and(|value| is_targeted_continuation(value))
        {
            // Target-based intent belongs to the pending turn, not compaction. Preserve the
            // legacy timestamp path until servers can admit pre-turn compaction separately.
            metadata.extra.remove("misalignment_override");
        }
        CodexResponsesMetadata {
            window_id,
            request_kind: Some(request_kind),
            client_session: self.client_session.get().cloned(),
            ..metadata
        }
    }

    pub(crate) fn set_parent_turn_id(&self, parent_turn_id: String) {
        if parent_turn_id.trim().is_empty() {
            return;
        }
        let _ = self.parent_turn_id.set(parent_turn_id);
    }

    pub(crate) fn parent_turn_id(&self) -> Option<String> {
        self.parent_turn_id.get().cloned()
    }

    pub(crate) fn set_initiating_agent_path(&self, initiating_agent_path: AgentPath) {
        let _ = self.initiating_agent_path.set(initiating_agent_path);
    }

    pub(crate) fn initiating_agent_path(&self) -> Option<&AgentPath> {
        self.initiating_agent_path.get()
    }

    pub(crate) fn set_root_turn_id(&self, root_turn_id: String) {
        if root_turn_id.trim().is_empty() {
            return;
        }
        let _ = self.root_turn_id.set(root_turn_id);
    }

    pub(crate) fn set_turn_trigger(&self, turn_trigger: String) {
        if turn_trigger.trim().is_empty() {
            return;
        }
        let _ = self.turn_trigger.set(turn_trigger);
    }

    pub(crate) fn current_turn_trigger(&self) -> Option<String> {
        self.turn_trigger.get().cloned()
    }

    pub(crate) fn root_turn_id(&self) -> Option<String> {
        self.root_turn_id.get().cloned()
    }

    pub(crate) fn apply_start_responsesapi_client_metadata(
        &self,
        update: ResponsesApiClientMetadataUpdate,
    ) {
        // The request that starts a turn supplies its attribution.
        // These reserved keys are filtered out of model and tool metadata below.
        let launch_value = |key: &str| {
            update
                .patch
                .as_ref()
                .and_then(|map| map.get(key))
                .or_else(|| update.replacement.as_ref().and_then(|map| map.get(key)))
        };
        // Responses parses and validates this value. Keep the original string within the cap.
        if let Some(raw) = launch_value(CLIENT_SESSION_VIRTUAL_HEADER)
            && raw.len() <= MAX_EXTRA_METADATA_VALUE_BYTES
        {
            let _ = self.client_session.set(raw.clone());
        }
        self.update_responsesapi_client_metadata(update);
    }

    /// Capture client attribution without carrying the parent's review or routing intent.
    pub(crate) fn client_metadata_for_child(&self) -> HashMap<String, String> {
        self.responsesapi_client_metadata
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|(key, _)| {
                !matches!(
                    key.as_str(),
                    "misalignment_override" | "parent_response_id" | "mcp_request_meta"
                )
            })
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }

    pub(crate) fn update_responsesapi_client_metadata(
        &self,
        update: ResponsesApiClientMetadataUpdate,
    ) {
        let replacement = update.replacement.map(filter_extra_metadata);
        let patch = update.patch.map(filter_extra_metadata).unwrap_or_default();
        if replacement.is_none() && patch.is_empty() {
            return;
        }
        let mut current = self
            .responsesapi_client_metadata
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let continuation = current
            .get("misalignment_override")
            .filter(|value| is_targeted_continuation(value))
            .cloned();
        if let Some(replacement) = replacement {
            *current = replacement;
        }
        current.extend(patch);
        if let Some(continuation) = continuation {
            // Steering may update other metadata, but cannot replace the reviewed block.
            current.insert("misalignment_override".to_string(), continuation);
        }
    }

    pub(crate) fn set_responses_api_metadata(
        &self,
        responses_api_metadata: BTreeMap<String, String>,
    ) {
        // Preserve the legacy public config value as ordinary turn metadata.
        let mut responses_api_metadata = responses_api_metadata;
        let configured_client_session =
            responses_api_metadata.remove_entry(CLIENT_SESSION_VIRTUAL_HEADER);
        let mut metadata = filter_extra_metadata(responses_api_metadata);
        metadata.extend(configured_client_session);
        // Only explicit per-turn metadata can acknowledge a reviewed block.
        metadata.remove("misalignment_override");
        *self
            .responses_api_metadata
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = metadata;
    }

    fn responses_metadata_template(&self) -> CodexResponsesMetadata {
        let mut metadata = self.mcp_metadata_template();
        if metadata.parent_thread_id.is_some() {
            metadata.forked_from_thread_id = None;
        }
        metadata.extra.extend(
            self.responses_api_metadata
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone(),
        );
        metadata
    }

    fn mcp_metadata_template(&self) -> CodexResponsesMetadata {
        let mut extra = self
            .responsesapi_client_metadata
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        // Extract Guardian's internal parent before filtering configured metadata keys.
        // Ordinary app-server client metadata stays in `extra`.
        let parent_response_id =
            if self.subagent_header.as_deref() == Some(crate::guardian::GUARDIAN_REVIEWER_NAME) {
                extra.remove("parent_response_id")
            } else {
                None
            };
        for key in self
            .responses_api_metadata
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .keys()
        {
            extra.remove(key);
        }
        CodexResponsesMetadata {
            parent_response_id,
            turn_id: Some(self.turn_id.clone()),
            agent_name: Some(self.agent_name.clone()),
            forked_from_thread_id: self.forked_from_thread_id,
            parent_thread_id: self.parent_thread_id,
            parent_turn_id: self.parent_turn_id.get().cloned(),
            root_turn_id: self.root_turn_id(),
            subagent_header: self.subagent_header.clone(),
            subagent_kind: self.subagent_kind.clone(),
            auto_review_enabled: Some(self.auto_review_enabled),
            node_repl_auto_review_required: Some(self.node_repl_auto_review_required),
            node_repl_disabled: Some(self.node_repl_disabled),
            tool_namespaces_info: None,
            extra,
            ..CodexResponsesMetadata::new(
                self.session_id.clone(),
                self.thread_id.clone(),
                String::new(),
            )
        }
    }
}

#[cfg(test)]
#[path = "turn_metadata_tests.rs"]
mod tests;
