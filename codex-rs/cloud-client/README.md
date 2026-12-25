# Codex cloud client

`codex-cloud-client` is a Rust client for the cloud ThreadService, over native gRPC on HTTP/2: it
reads, resumes, attaches to and submits input to cloud threads. It needs no protobuf compiler to
build, and it does not use the HTTP `/grpc` JSON gateway.

## Try it

From `codex-rs`, with a ChatGPT bearer token in `CODEX_CLOUD_ACCESS_TOKEN` and the account ID in
`CODEX_CLOUD_ACCOUNT_ID`, attach to an existing thread and print the kinds of its events:

```sh
cargo run -p codex-cloud-client --example attach -- "<GRPC_ORIGIN>" "<THREAD_ID>"
```

To also send one message after attaching (with `StartIfIdle`), add a client message ID and the
text:

```sh
cargo run -p codex-cloud-client --example attach -- "<GRPC_ORIGIN>" "<THREAD_ID>" "<MESSAGE_ID>" '<TEXT>'
```

`<GRPC_ORIGIN>` is scheme, host and port, with no path. No production URL is built in.

## Connecting

`Client::new(factory, endpoint, credentials)` takes an `HttpClientFactory`, the gRPC origin and
`Credentials::new(token, account_id)`.

- The origin must be HTTPS. Plain HTTP is accepted only for a loopback address, and then bypasses
  proxies.
- The factory supplies proxy, custom CA and network policy. Redirects are refused.
- Build a new client after a login or account change.
- A message is at most 64 MiB.
- Setting up a call has a 150-second deadline. A live stream has no idle deadline.

## Methods

Mutations and `resume` are never retried. After a timeout or disconnect one may have been
admitted: read the server's state before trying again. `read_thread`, `list_threads`,
`list_turns`, `list_items` and the setup of `attach` retry once, within the original deadline,
when a malformed gRPC status retires the connection pool.

| Method                                              | What it does                                                         |
| --------------------------------------------------- | -------------------------------------------------------------------- |
| `list_threads`                                      | One page of threads.                                                 |
| `read_thread`, `read_thread_name`                   | A thread's snapshot, or its name.                                    |
| `set_thread_name`, `archive_thread`, `unarchive_thread` | Rename, archive or unarchive a thread.                           |
| `activate`                                          | Load a thread and return its resolved settings, without its turns.   |
| `resume`                                            | Resume a thread. With `wait = false`, success means admission only.  |
| `attach`                                            | Stream a thread's live events.                                       |
| `list_turns`, `list_items`                          | One page of stored turns, or of the items of a turn or thread.       |
| `add_user_message`                                  | Submit text and images.                                              |
| `interrupt_turn`                                    | Interrupt one turn. The thread and its queued input stay.            |
| `prewarm_default_thread`, `prewarm_thread`          | Prepare a new thread in the default or a chosen managed environment. |
| `list_saved_environments`, `list_models`            | The account's saved environments, and the model catalog.             |
| `attach_realtime`                                   | A realtime JSON-RPC connection, not subscribed to a thread.          |

### Attach

`attach` gives live events only: no history, no replay, no reconnect. It checks for buffered
trailers without waiting for the first event, so once it returns the caller can send a message
even if the stream is still quiet. The stream ends at its first error: reconnect and reload
history then, since a new `attach` delivers only live events and could miss the turn's
completion. Dropping the stream detaches without stopping the thread or answering approvals.

`Event::Transcript` carries decoded text, command output, patch, item and turn updates.
`Event::Notification` and `Event::ServerRequest` are the raw protobuf payloads. `Debug` output of
events, errors and credentials is redacted.

### History

`list_turns` and `list_items` return one page in server order, with `next_cursor` and
`backwards_cursor`. Reuse a cursor only with the same account, thread and filters: keep the sort
order for `next_cursor` and reverse it for `backwards_cursor`.

History and `attach` share no revision or cursor, and a fetched page may already hold text that
buffered deltas carry. After a disconnect, reload history instead of appending deltas to it.

### Submitting input

`add_user_message` takes ordered `UserMessageInput::Text` and `UserMessageInput::Image` parts and a
`SubmissionMode`: `StartIfIdle`, `Steer` or `Queue`.

- An image is an `ImageReference::FileId`, or an `ImageReference::Url` with an inline `data:`
  URL. HTTP image URLs are rejected.
- A request with images is at most 3.75 MiB encoded.
- Store a unique `client_user_message_id` with each input, and resend with the same ID: the
  service reports a duplicate.
- Success means admission (started, steered, queued or duplicate), not completion.

`MutationError::InvalidRequest` means nothing was sent. `MutationError::OutcomeUnknown` means the
request may have been admitted, whatever the status code.

### Prewarm

`prewarm_default_thread(model, model_provider)` returns the new thread's identity and resolved
settings. The service chooses the executor and paths, and lists the thread once it admits the
first user message. A timeout can leave a prepared thread whose identity was never received.
