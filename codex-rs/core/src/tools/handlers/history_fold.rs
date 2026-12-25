// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `search_history` and `read_history`: the model finds items of its history and reads them
//! back by id (`crate::history_fold`); their output goes at the end of the conversation like
//! any tool's, so the request before stays a prefix of the next. `fold_history` puts
//! summaries in place of stretches of it.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use codex_history::HistoryFoldRecord;
use codex_protocol::ThreadId;
use codex_thread_store::LoadThreadHistoryParams;
use codex_thread_store::PersistContext;
use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolName;
use codex_tools::ToolSpec;
use codex_utils_output_truncation::TruncationPolicy;
use codex_utils_output_truncation::approx_token_count;
use serde::Deserialize;

use crate::function_tool::FunctionCallError;
use crate::history_fold::Archive;
use crate::history_fold::FoldLimits;
use crate::history_fold::FoldRequest;
use crate::history_fold::HistoryRef;
use crate::history_fold::Refusal;
use crate::history_fold::ResolveError;
use crate::history_fold::fold_header;
use crate::history_fold::namespace;
use crate::history_fold::overview;
use crate::history_fold::plan;
use crate::history_fold::range_text;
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
pub(crate) const FOLD_HISTORY: &str = "fold_history";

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
    let parent: ThreadId = invocation
        .step_context
        .turn
        .session_source
        .parent_thread_id()?;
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
                        codex_prompt_texts::text!("core/tools/handlers/history_fold/ids_param.md")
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
                            codex_prompt_texts::text!("core/tools/handlers/history_fold/bad_id.md"),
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
            let policy: TruncationPolicy = invocation
                .step_context
                .turn
                .model_info()
                .truncation_policy
                .into();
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

pub struct FoldHistoryHandler;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FoldHistoryArgs {
    folds: Vec<FoldArgs>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FoldArgs {
    from: String,
    to: String,
    topic: String,
    summary: String,
}

fn described_string(description: &str) -> JsonSchema {
    JsonSchema::string(Some(description.to_string()))
}

impl ToolExecutor<ToolInvocation> for FoldHistoryHandler {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(FOLD_HISTORY)
    }

    fn spec(&self) -> ToolSpec {
        let fold = JsonSchema::object(
            BTreeMap::from([
                (
                    "from".to_string(),
                    described_string(codex_prompt_texts::text!(
                        "core/tools/handlers/history_fold/from_param.md"
                    )),
                ),
                (
                    "to".to_string(),
                    described_string(codex_prompt_texts::text!(
                        "core/tools/handlers/history_fold/to_param.md"
                    )),
                ),
                (
                    "topic".to_string(),
                    described_string(codex_prompt_texts::text!(
                        "core/tools/handlers/history_fold/topic_param.md"
                    )),
                ),
                (
                    "summary".to_string(),
                    described_string(codex_prompt_texts::text!(
                        "core/tools/handlers/history_fold/summary_param.md"
                    )),
                ),
            ]),
            Some(
                ["from", "to", "topic", "summary"]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
            ),
            /*additional_properties*/ Some(false.into()),
        );
        let mut spec = function_tool(
            FOLD_HISTORY,
            codex_prompt_texts::text!("core/tools/handlers/history_fold/fold_description.md"),
            BTreeMap::from([(
                "folds".to_string(),
                JsonSchema::array(
                    fold,
                    Some(
                        codex_prompt_texts::text!(
                            "core/tools/handlers/history_fold/folds_param.md"
                        )
                        .to_string(),
                    ),
                ),
            )]),
            &["folds"],
        );
        if let ToolSpec::Function(tool) = &mut spec {
            tool.strict = true;
        }
        spec
    }

    fn handle(&self, invocation: ToolInvocation) -> codex_tools::ToolExecutorFuture<'_> {
        Box::pin(async move {
            let args: FoldHistoryArgs =
                parse_arguments(&arguments(&invocation.payload, FOLD_HISTORY)?)?;
            let session = &invocation.session;
            let own = namespace(session.thread_id());
            let requests = args
                .folds
                .into_iter()
                .map(|fold| FoldRequest {
                    from: fold.from,
                    to: fold.to,
                    topic: fold.topic,
                    summary: fold.summary,
                })
                .collect::<Vec<_>>();
            let history = session.clone_history().await;
            let planned = plan(
                &own,
                history.annotated_items(),
                &requests,
                FoldLimits::default(),
            );
            let all_folded = planned.iter().all(Result::is_ok);
            let mut number = archive(session).await.next_fold_number();
            let mut lines = Vec::new();
            for result in planned {
                let fold = match result {
                    Ok(fold) => fold,
                    Err(refusal) => {
                        lines.push(refusal_text(&refusal));
                        continue;
                    }
                };
                let summary_tokens = approx_token_count(&fold.summary) as u64;
                let record = HistoryFoldRecord {
                    namespace: own.clone(),
                    number,
                    first_sequence: fold.first_sequence,
                    last_sequence: fold.last_sequence,
                    replaces: fold
                        .replaces
                        .iter()
                        .filter(|(namespace, _)| *namespace == own)
                        .map(|(_, number)| *number)
                        .collect(),
                    skills: fold.skills.clone(),
                    topic: fold.topic.clone(),
                    source_tokens: u64::try_from(fold.source_tokens).unwrap_or(0),
                    summary_tokens,
                    call_id: all_folded.then(|| invocation.call_id.to_string()),
                };
                if session
                    .apply_history_fold(fold_header(record, &fold.summary))
                    .await
                {
                    let range = format!(
                        "{own}/{}",
                        range_text(fold.first_sequence, fold.last_sequence)
                    );
                    lines.push(format!(
                        codex_prompt_texts::text!("core/tools/handlers/history_fold/folded.md"),
                        range = range,
                        fold = crate::references::fold(&own, number),
                        source = fold.source_tokens,
                        summary = summary_tokens
                    ));
                    number += 1;
                }
            }
            Ok(text(lines.join("\n")))
        })
    }
}

impl CoreToolRuntime for FoldHistoryHandler {}

fn refusal_text(refusal: &Refusal) -> String {
    match refusal {
        Refusal::UnknownId(id) => format!(
            codex_prompt_texts::text!("core/tools/handlers/history_fold/fold_unknown_id.md"),
            id = id
        ),
        Refusal::Reversed { from, to } => format!(
            codex_prompt_texts::text!("core/tools/handlers/history_fold/fold_reversed.md"),
            from = from,
            to = to
        ),
        Refusal::Instructions { range } => format!(
            codex_prompt_texts::text!("core/tools/handlers/history_fold/fold_instructions.md"),
            range = range
        ),
        Refusal::RecentZone {
            range,
            first_recent,
        } => format!(
            codex_prompt_texts::text!("core/tools/handlers/history_fold/fold_recent.md"),
            range = range,
            first_recent = first_recent
        ),
        Refusal::TooSmall { range, tokens, min } => format!(
            codex_prompt_texts::text!("core/tools/handlers/history_fold/fold_too_small.md"),
            range = range,
            tokens = tokens,
            min = min
        ),
        Refusal::SummaryTooLong {
            range,
            summary,
            max,
        } => format!(
            codex_prompt_texts::text!("core/tools/handlers/history_fold/fold_summary_long.md"),
            range = range,
            summary = summary,
            max = max
        ),
        Refusal::Overlap { range } => format!(
            codex_prompt_texts::text!("core/tools/handlers/history_fold/fold_overlap.md"),
            range = range
        ),
    }
}
