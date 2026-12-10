// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `search_history` and `read_history`: the model finds items of its history and reads them
//! back by id (`crate::history_fold`). Both only read; their output goes at the end of the
//! conversation like any tool's, so the request before stays a prefix of the next.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use codex_protocol::ThreadId;
use codex_thread_store::LoadThreadHistoryParams;
use codex_thread_store::PersistContext;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use codex_utils_output_truncation::TruncationPolicy;
use serde::Deserialize;

use crate::function_tool::FunctionCallError;
use crate::history_fold::Archive;
use crate::history_fold::HistoryRef;
use crate::history_fold::ResolveError;
use crate::history_fold::namespace;
use crate::history_fold::overview;
use crate::session::session::Session;
use crate::tools::context::FunctionToolOutput;
use crate::tools::context::ToolInvocation;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::tools::context::boxed_tool_output;
use crate::tools::handlers::parse_arguments;
use crate::tools::registry::CoreToolRuntime;
use crate::tools::registry::ToolExecutor;

pub(crate) const SEARCH_HISTORY: &str = "search_history";
pub(crate) const READ_HISTORY: &str = "read_history";

const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 100;

fn function_tool(
    name: &str,
    description: &str,
    properties: BTreeMap<String, JsonSchema>,
    required: &[&str],
) -> ToolSpec {
    ToolSpec::Function(ResponsesApiTool {
        name: name.to_string(),
        description: description.to_string(),
        strict: false,
        defer_loading: None,
        parameters: JsonSchema::object(
            properties,
            Some(required.iter().map(|name| (*name).to_string()).collect()),
            /*additional_properties*/ Some(false.into()),
        ),
        output_schema: None,
    })
}

fn arguments(payload: &ToolPayload, tool: &str) -> Result<String, FunctionCallError> {
    match payload {
        ToolPayload::Function { arguments } => Ok(arguments.clone()),
        _ => Err(FunctionCallError::RespondToModel(format!(
            "{tool} handler received unsupported payload"
        ))),
    }
}

fn text(text: String) -> Box<dyn ToolOutput> {
    boxed_tool_output(FunctionToolOutput::from_text(text, Some(true)))
}

fn respond(message: String) -> FunctionCallError {
    FunctionCallError::RespondToModel(message)
}

/// The thread's history as stored, every item whole, or the live history when the thread
/// stores none (an ephemeral session).
async fn archive(session: &Session) -> Archive {
    let thread_id = session.thread_id();
    if let Some(live_thread) = session.live_thread() {
        session
            .ensure_rollout_materialized(PersistContext::Standard)
            .await;
        if let Err(err) = session.flush_rollout().await {
            tracing::warn!("history read before the rollout was flushed: {err}");
        }
        match live_thread.load_history(/*include_archived*/ true).await {
            Ok(history) => return Archive::new(thread_id, &history.items),
            Err(err) => tracing::warn!("could not load the stored history: {err}"),
        }
    }
    let history = session.clone_history().await;
    Archive::from_live(thread_id, history.annotated_items())
}

/// The stored history of the thread that started this one as a subagent, when `wanted` is
/// that thread's namespace: a subagent reads its parent's items by the parent's ids.
async fn parent_archive(invocation: &ToolInvocation, wanted: &str) -> Option<Archive> {
    let parent: ThreadId = invocation.turn.session_source.parent_thread_id()?;
    if namespace(parent) != wanted {
        return None;
    }
    match invocation
        .session
        .services
        .thread_store
        .load_history(LoadThreadHistoryParams {
            thread_id: parent,
            include_archived: true,
        })
        .await
    {
        Ok(history) => Some(Archive::new(parent, &history.items)),
        Err(err) => {
            tracing::warn!("could not load the parent thread's history: {err}");
            None
        }
    }
}

pub struct SearchHistoryHandler;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchHistoryArgs {
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

impl ToolExecutor<ToolInvocation> for SearchHistoryHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(SEARCH_HISTORY)
    }

    fn supports_parallel_tool_calls(&self) -> bool {
        true
    }

    fn spec(&self) -> ToolSpec {
        function_tool(
            SEARCH_HISTORY,
            codex_prompt_texts::text!("core/tools/handlers/history_fold/search_description.md"),
            BTreeMap::from([
                (
                    "query".to_string(),
                    JsonSchema::string(Some(
                        codex_prompt_texts::text!(
                            "core/tools/handlers/history_fold/query_param.md"
                        )
                        .to_string(),
                    )),
                ),
                (
                    "limit".to_string(),
                    JsonSchema::integer(Some(
                        codex_prompt_texts::text!(
                            "core/tools/handlers/history_fold/limit_param.md"
                        )
                        .to_string(),
                    )),
                ),
            ]),
            &[],
        )
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(async move {
            let args: SearchHistoryArgs =
                parse_arguments(&arguments(&invocation.payload, SEARCH_HISTORY)?)?;
            let query = args.query.unwrap_or_default();
            if query.trim().is_empty() {
                let own = namespace(invocation.session.thread_id());
                let history = invocation.session.clone_history().await;
                return Ok(text(overview(&own, history.annotated_items()).join("\n")));
            }
            let limit = args.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
            let hits = archive(&invocation.session).await.search(&query, limit);
            if hits.is_empty() {
                return Ok(text(format!(
                    codex_prompt_texts::text!("core/tools/handlers/history_fold/no_matches.md"),
                    query = query.trim()
                )));
            }
            Ok(text(
                hits.into_iter()
                    .map(|hit| hit.line)
                    .collect::<Vec<String>>()
                    .join("\n"),
            ))
        })
    }
}

impl CoreToolRuntime for SearchHistoryHandler {}

pub struct ReadHistoryHandler;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadHistoryArgs {
    ids: Vec<String>,
}

impl ToolExecutor<ToolInvocation> for ReadHistoryHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(READ_HISTORY)
    }

    fn supports_parallel_tool_calls(&self) -> bool {
        true
    }

    fn spec(&self) -> ToolSpec {
        function_tool(
            READ_HISTORY,
            codex_prompt_texts::text!("core/tools/handlers/history_fold/read_description.md"),
            BTreeMap::from([(
                "ids".to_string(),
                JsonSchema::array(
                    JsonSchema::string(None),
                    Some(
                        codex_prompt_texts::text!(
                            "core/tools/handlers/history_fold/ids_param.md"
                        )
                        .to_string(),
                    ),
                ),
            )]),
            &["ids"],
        )
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(async move {
            let args: ReadHistoryArgs =
                parse_arguments(&arguments(&invocation.payload, READ_HISTORY)?)?;
            let own = namespace(invocation.session.thread_id());
            let own_archive = archive(&invocation.session).await;
            // A fold's id names the originals it covers.
            let references = args
                .ids
                .iter()
                .map(|id| match own_archive.fold_ref(id) {
                    Some(reference) => reference.map_err(resolve_error),
                    None => HistoryRef::parse(id, &own).map_err(|id| {
                        respond(format!(
                            codex_prompt_texts::text!(
                                "core/tools/handlers/history_fold/bad_id.md"
                            ),
                            id = id
                        ))
                    }),
                })
                .collect::<Result<Vec<HistoryRef>, FunctionCallError>>()?;
            let mut parent: Option<Archive> = None;
            let mut seen = BTreeSet::new();
            let mut parts = Vec::new();
            for reference in &references {
                if !own_archive.knows(&reference.namespace)
                    && parent
                        .as_ref()
                        .is_none_or(|parent| !parent.knows(&reference.namespace))
                {
                    parent = parent_archive(&invocation, &reference.namespace).await;
                }
                let archive = match &parent {
                    Some(parent)
                        if !own_archive.knows(&reference.namespace)
                            && parent.knows(&reference.namespace) =>
                    {
                        parent
                    }
                    _ => &own_archive,
                };
                let items = archive.resolve(reference).map_err(resolve_error)?;
                for (sequence, item) in items {
                    if seen.insert((archive.own_namespace().to_string(), sequence)) {
                        parts.push((sequence, archive.render(sequence, item)));
                    }
                }
            }
            let body = parts
                .iter()
                .map(|(_, part)| part.as_str())
                .collect::<Vec<&str>>()
                .join("\n");
            let policy: TruncationPolicy = invocation.turn.model_info().truncation_policy.into();
            if body.len() <= policy.byte_budget() {
                return Ok(text(body));
            }
            let first = parts.first().map_or(0, |(sequence, _)| *sequence);
            let last = parts.last().map_or(0, |(sequence, _)| *sequence);
            let name = format!("history-{own}-{first}-{last}");
            let bytes = body.len();
            let path = crate::unified_exec::output_spill::keep_text(
                invocation.session.thread_id(),
                &name,
                body,
            )
            .await
            .map_err(|err| {
                respond(format!(
                    codex_prompt_texts::text!("core/tools/handlers/history_fold/save_failed.md"),
                    err = err
                ))
            })?;
            let items = parts
                .iter()
                .map(|(_, part)| part.lines().next().unwrap_or_default())
                .collect::<Vec<&str>>()
                .join("\n");
            Ok(text(format!(
                codex_prompt_texts::text!("core/tools/handlers/history_fold/read_saved.md"),
                count = parts.len(),
                bytes = bytes,
                path = path.display(),
                items = items
            )))
        })
    }
}

impl CoreToolRuntime for ReadHistoryHandler {}

fn resolve_error(error: ResolveError) -> FunctionCallError {
    respond(match error {
        ResolveError::UnknownNamespace(namespace) => format!(
            codex_prompt_texts::text!("core/tools/handlers/history_fold/unknown_namespace.md"),
            namespace = namespace
        ),
        ResolveError::NoItems(id) => format!(
            codex_prompt_texts::text!("core/tools/handlers/history_fold/no_items.md"),
            id = id
        ),
    })
}
