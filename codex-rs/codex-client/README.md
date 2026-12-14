# codex-client

Request policy on top of `codex-http-client`, with no knowledge of any API.

- Endpoint configuration: `Provider` (base URL, headers, query parameters, retry settings, stream idle timeout) and `RetryConfig`.
- Retries for unary and streaming calls: `RetryPolicy`, `RetryOn`, `run_with_retry`, `backoff`.
- `sse_stream` turns a byte stream into raw SSE `data:` frames; an error, an idle timeout or an early close arrives as `Err(StreamError)`.
- `RequestTelemetry` is the callback a caller implements to observe each request attempt.
- Every type of `codex-http-client` is re-exported, with `HttpClient` also as `CodexHttpClient` and `RequestBuilder` as `CodexRequestBuilder`.
