// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The hook input of the model's call, kept while the Codex runtime it delegates to runs.
//!
//! `Write`, `Edit` and `NotebookEdit` hand their change to the runtime of `apply_patch`,
//! which asks for approval of a patch. A `PermissionRequest` hook is told about the call
//! the model made, as its `PreToolUse` and `PostToolUse` hooks are: the tool's own name and
//! input (Claude Code's hook input), not the patch the tool turned it into. The dispatch
//! of the call records that input here by call id and the approval reads it.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;

use codex_extension_api::ExtensionData;
use codex_protocol::claude_tools;

use crate::tools::context::ToolInvocation;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::sandboxing::PermissionRequestPayload;

/// The hook inputs of the calls that are running, by call id.
#[derive(Default)]
struct ModelCallHookInputs(Mutex<HashMap<String, PermissionRequestPayload>>);

/// Keeps a call's hook input on record until the call is over.
pub(crate) struct ModelCallHookInput {
    inputs: Arc<ModelCallHookInputs>,
    call_id: String,
}

impl Drop for ModelCallHookInput {
    fn drop(&mut self) {
        self.inputs
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.call_id);
    }
}

/// Records the hook input of `invocation` for the approvals its runtime asks for, when
/// `runtime` is a Claude Code tool that changes files through `apply_patch`.
pub(crate) fn record(
    runtime: &dyn CoreToolRuntime,
    invocation: &ToolInvocation,
) -> Option<ModelCallHookInput> {
    if !invocation.tool_name.is_default_namespace()
        || claude_tools::codex_tool_for(&invocation.tool_name.name) != Some("apply_patch")
    {
        return None;
    }
    let payload = runtime.pre_tool_use_payload(invocation)?;
    Some(record_payload(
        &invocation.session.services.session_extension_data,
        &invocation.call_id,
        PermissionRequestPayload {
            tool_name: payload.tool_name,
            tool_input: payload.tool_input,
            tool_cwd: None,
        },
    ))
}

fn record_payload(
    session_store: &ExtensionData,
    call_id: &str,
    payload: PermissionRequestPayload,
) -> ModelCallHookInput {
    let inputs = session_store.get_or_init(ModelCallHookInputs::default);
    inputs
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(call_id.to_string(), payload);
    ModelCallHookInput {
        inputs,
        call_id: call_id.to_string(),
    }
}

/// The hook input of the model's call `call_id`, when its dispatch recorded one.
pub(crate) fn for_call(
    session_store: &ExtensionData,
    call_id: &str,
) -> Option<PermissionRequestPayload> {
    session_store
        .get::<ModelCallHookInputs>()?
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(call_id)
        .cloned()
}

#[cfg(test)]
#[path = "model_call_hook_input_tests.rs"]
mod tests;
