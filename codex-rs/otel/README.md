# codex-otel

`codex-otel` exports logs, traces and metrics over OpenTelemetry (OTLP). Nothing leaves the
process unless `[otel]` in `config.toml` names an exporter: each of `exporter` (logs),
`trace_exporter` and `metrics_exporter` is `"none"` when not set. The `[otel]` keys are listed in
[docs/config.md](../../docs/config.md).

The crate root exports:

- `OtelProvider`, built from `OtelSettings`: the log, trace and metric exporters.
- `SessionTelemetry`: session events and metrics with the session's metadata attached.
- `MetricsClient` and `MetricsConfig`: counters, histograms, gauges and timers.
- Trace-context helpers such as `current_span_w3c_trace_context`.

## Exporters

| `[otel]` value | Destination                                                                 |
| -------------- | --------------------------------------------------------------------------- |
| `"none"`       | Nothing is exported.                                                        |
| `otlp-http`    | A collector at `endpoint`, `protocol = "binary"` or `"json"`.               |
| `otlp-grpc`    | A collector at `endpoint`.                                                  |
| `"gateway"`    | The gateway of a managed `[gateway]` enrollment, with its saved OAuth login. |

```toml
[otel]
exporter = { otlp-http = { endpoint = "<LOGS_URL>", protocol = "json" } }
trace_exporter = { otlp-grpc = { endpoint = "<COLLECTOR_URL>" } }
metrics_exporter = "gateway"
```

`otlp-http` endpoints are per signal: setting `exporter` sends no traces or metrics.
`otlp-http` and `otlp-grpc` also take `headers` and `tls`.

### Gateway

`"gateway"` sends binary OTLP/HTTP to `/v1/logs`, `/v1/metrics` and `/v1/traces` under the
enrolled gateway URL, also when another provider handles inference. It needs gateway OAuth with
header delivery, `Authorization: Bearer` unless managed `requirements.toml` names another header:

```toml
[gateway.auth.delivery]
kind = "header"
name = "<HEADER_NAME>"
```

Sign in to the gateway first: a background export never opens a browser. A 401 allows one token
refresh and one replay of the batch. Redirects are refused.

While managed OAuth discovery is pending the signal stays off. An exporter cannot take both the
gateway login and `otel.headers_helper`, and an `otlp-http` exporter never receives the gateway
login.

## Tracing and logs

Build an `OtelProvider` from `OtelSettings` and attach its layers to the `tracing_subscriber`
registry. `try_new` returns `None` when every exporter is `OtelExporter::None`.

```rust
use codex_http_client::{HttpClientFactory, OutboundProxyPolicy};
use codex_otel::OtelExporter;
use codex_otel::OtelHttpProtocol;
use codex_otel::OtelSettings;
use codex_otel::OtelProvider;
use tracing_subscriber::prelude::*;

let settings = OtelSettings {
    headers_helper: None,
    http_client_factory: HttpClientFactory::new(OutboundProxyPolicy::ReqwestDefault),
    environment: "dev".to_string(),
    service_name: "codex-cli".to_string(),
    service_version: env!("CARGO_PKG_VERSION").to_string(),
    exporter: OtelExporter::OtlpHttp {
        auth: None,
        endpoint: "https://otlp.example.com/v1/logs".to_string(),
        headers: std::collections::HashMap::new(),
        protocol: OtelHttpProtocol::Binary,
        tls: None,
    },
    trace_exporter: OtelExporter::OtlpHttp {
        auth: None,
        endpoint: "https://otlp.example.com/v1/traces".to_string(),
        headers: std::collections::HashMap::new(),
        protocol: OtelHttpProtocol::Binary,
        tls: None,
    },
    metrics_exporter: OtelExporter::None,
    runtime_metrics: false,
    span_attributes: std::collections::HashMap::new(),
    resource_attributes: std::collections::HashMap::new(),
    tracestate: std::collections::BTreeMap::new(),
};

if let Some(provider) = OtelProvider::try_new(&settings)? {
    let registry = tracing_subscriber::registry()
        .with(provider.logger_layer())
        .with(provider.tracing_layer());
    registry.init();
}
```

### Custom resource attributes

Use one string-to-string map to attach resource metadata to explicitly configured
OTLP log, trace, and metric destinations (HTTP or gRPC):

```toml
[otel.resource_attributes]
"deployment.team.name" = "platform"
"deployment.environment.name" = "production"
```

These values appear on OTLP `ResourceLogs`, `ResourceSpans`, and
`ResourceMetrics`, not on individual records, spans, or metric data points.
Configuring resource metadata does not enable any exporter.

SDK resource detection is retained. Precedence, from highest to lowest, is:
the program's built-ins, configured resource attributes, then SDK-detected attributes
(including `OTEL_RESOURCE_ATTRIBUTES`). `service.name`, `service.version`, `env`,
and `host.name` are reserved even on signals that do not emit all of them.
Metrics also preserve their detected `os` and `os_version` values. Omitting the
map leaves existing resources unchanged. Existing environment-variable handling
is preserved, but no environment variables or intermediary collector are required
to configure this map.

An empty attribute key is ignored with a startup warning; other valid entries
are retained. Values must be strings. Managed requirements can set individual
keys in the same map: higher-priority managed values win while unrelated user
keys remain editable. Built-in precedence still applies to managed metadata.
Treat these values as exported metadata and do not put credentials in them.

`[otel.span_attributes]` adds attributes to every exported span. Each `[otel.tracestate.<MEMBER>]`
table is encoded as semicolon-separated `key:value` fields in that W3C tracestate member, and
added to a member the propagated context already has, keeping its other fields:

```toml
[otel.span_attributes]
"example.trace_attr" = "enabled"

[otel.tracestate.example]
alpha = "one"
beta = "two"
```

An entry that is not valid W3C tracestate is ignored at config load, with a startup warning.

## Session events

`SessionTelemetry` attaches the session's metadata to each event it records:

```rust
use codex_otel::SessionTelemetry;

let manager = SessionTelemetry::new(
    conversation_id,
    model,
    slug,
    account_id,
    account_email,
    auth_mode,
    originator,
    log_user_prompts,
    terminal_type,
    session_source,
);

manager.user_prompt(&prompt_items);
```

The three events below go to the log exporter (`otel.exporter`) only: not to traces, local
state logs or the feedback log buffer.

### Skill invocation logs

`codex.skill_invocation` is logged for each explicit skill injection and each detected implicit
use, once per skill in a turn for implicit use. It needs no opt-in beyond the log exporter.

It carries `skill.name`, `skill.invocation_type` (`explicit` or `implicit`), `conversation.id`,
`turn.id`, `model`, `app.version`, `originator`, and where known `skill.scope`, `skill.plugin_id`,
`auth_mode`, `user.id` and `user.account_id`. It carries no skill contents, paths, prompts, tool
arguments or tool output.

### Agent response logs

`otel.log_agent_responses = true` (default `false`) logs `codex.agent_response` for each completed
assistant message marked `final_answer`, of main agents and spawned task agents. Internal, review,
compaction and memory agents, commentary, streaming deltas and history replay are left out.

The response text can be sensitive. It is exported without memory-citation markup, cut to 65,536
UTF-8 bytes at a character boundary: `response_length` is the byte count before the cut and
`response_truncated` says whether text was cut.

Events also carry `agent.type` (`main` or `subagent`), `turn.id`, `item.id`, `conversation.id`,
and where known `parent.conversation.id`, `parent.turn.id`, `root.turn.id` and
`initiating.agent.path`. An item is logged once per turn, also when the turn fails later.

### Guardian assessment logs

`otel.log_guardian_assessments = true` (default `false`) logs `codex.guardian_assessment` when a
synchronous Guardian review finishes: the conversation, turn, review and target item IDs, status,
risk level, user authorization and rationale. `outcome` is `allow` or `deny` for a completed
assessment and absent for errors, timeouts and cancellations.

The rationale can be sensitive. It is cut to 65,536 UTF-8 bytes at a character boundary, with
`rationale_length` and `rationale_truncated` as above.

### Additional context key logs

On `codex_otel.log_only`, `codex.additional_context_key` records one event per submitted key on each
accepted request or steer (`key_source=additional_context`) and one per
registered section on each WorldState build (`key_source=world_state`).
Both paths log with the getter on or off. A submitted key and a section can
have the same name. The generated key index does not count as a submission.

Extension sections always report `can_defer=false` so their checkpoints
can advance even when they emit no text.

For coverage gaps, filter to `can_defer=true` and group by `slug` and
`selection`. Protected sections report `can_defer=false` and always use
normal rendering, even if the catalog omits them. `listed` and `unlisted`
describe membership in a configured list. `missing_list` means the field
was absent or null. Only eligible, unlisted or unconfigured keys can be
deferred when `getter_enabled=true`.

`value_bytes` is the exact UTF-8 length of a submitted value before
truncation, including zero for an empty value. WorldState sections have no
submitted value and omit the field. Logging never renders a section.
The event includes the key, client and session metadata, and available user
and account IDs. It omits values, entry names and emails. Submitted keys stay
out of metric labels.

On `codex_otel.trace_safe`, the event covers only registered WorldState sections.
It records `thread_id`, `turn_id`, the session SKU when available, catalog
membership and the rendered payload’s `byte_count`. The
`codex.world_state.byte_count` histogram groups nonempty renders by section
`key` and `delivery`. A retained section can report zero bytes in the log.

## Metrics

`MetricsConfig::otlp` exports through an `OtelExporter`; `MetricsConfig::in_memory` records into
an `InMemoryMetricExporter` for tests. Every metric recorded through `MetricsClient` goes to that
exporter and nowhere else.

OTLP metrics use delta temporality. `OTEL_EXPORTER_OTLP_METRICS_TEMPORALITY_PREFERENCE` takes
`delta`, `cumulative` or `lowmemory`, in any case; any other value keeps delta.

OTLP/HTTP JSON example:

```rust
use codex_otel::{MetricsClient, MetricsConfig, OtelExporter, OtelHttpProtocol};

let metrics = MetricsClient::new(MetricsConfig::otlp(
    "dev",
    "codex-cli",
    env!("CARGO_PKG_VERSION"),
    OtelExporter::OtlpHttp {
        auth: None,
        endpoint: "https://collector.example.com/v1/metrics".to_string(),
        headers: std::collections::HashMap::new(),
        protocol: OtelHttpProtocol::Json,
        tls: None,
    },
))?;

metrics.counter("codex.session_started", 1, &[("source", "tui")])?;
metrics.histogram("codex.request_latency", 83, &[("route", "chat")])?;
```

Record a histogram once. The OTLP provider keeps the original fixed buckets
(including custom boundaries) and exports a base-2 exponential histogram with
`v2` before the measurement. Examples include `codex.tool.call.v2.duration_ms`,
`codex.turn.v2.token_usage` and `exec_server_request_v2_duration_seconds`.
The two versions use independent readers with the same export interval and
shared OTLP transport. They arrive in separate requests, in either order, so
a collector can reject exponential histograms independently. Query
one version at a time to avoid double counting. Host-owned global meters choose
their own aggregation.

In-memory (tests):

```rust
let exporter = InMemoryMetricExporter::default();
let metrics = MetricsClient::new(MetricsConfig::in_memory(
    "test",
    "codex-cli",
    env!("CARGO_PKG_VERSION"),
    exporter.clone(),
))?;
metrics.counter("codex.turns", 1, &[("model", "gpt-5.1")])?;
metrics.shutdown()?; // flushes in-memory exporter
```

## WebSocket continuation

`codex.websocket.continuation` counts `response.create` send attempts, failed sends included.
Its tags are `mode` (`incremental` or `full`), `phase` (`warmup` or `generation`), `after_prewarm`
(`true` or `false`), `previous_item_type`, `current_item_type` and `reason`:

| Reason                                               | Meaning                                                  |
| ---------------------------------------------------- | -------------------------------------------------------- |
| `incremental`                                        | The previous response ID and the new input were sent.    |
| `no_previous_request`                                | First request of a fresh client.                         |
| `restored_history`, `restored_history_warmup`        | First request after loading resumed or forked history.   |
| `connection_closed`                                  | The previous socket was found closed.                    |
| `no_previous_response`, `no_previous_response_id`    | The previous response or its ID is not available.        |
| `input_shortened`, `input_mismatch`                  | The input does not extend the previous request's input.  |
| `<FIELD>_changed`                                    | A request field changed, such as `model` or `tools`.     |
| `guardian_replay`, `audio_retry`                     | Full input was forced for a Guardian replay or a retry.  |
| `other`                                              | A new connection was needed for another reason.          |

Every reason but `incremental` has `mode = full`. A reset reason is kept through reconnect
failures and turn boundaries until the next send.

## Trace context

```rust
use codex_otel::current_span_w3c_trace_context;
use codex_otel::set_parent_from_w3c_trace_context;
```

## Shutdown

- `OtelProvider::shutdown()` flushes and stops the exporters.
- `SessionTelemetry::shutdown_metrics()` flushes and shuts down the metrics provider.

Dropping either shuts down best-effort; call these to flush before exit.
