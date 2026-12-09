// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! How much of a model request repeats the request before it, as a provider's prompt cache
//! sees it.
//!
//! A provider caches a request by its prefix: the base instructions, the tool definitions,
//! then the conversation, item by item. A request is read from the cache as far as it is
//! byte for byte the one before, and uncached from the first byte that differs. The helpers
//! here cut a request body into those pieces, measure the prefix two requests share, and
//! mount a mock provider that reports the usage such a cache would.
//!
//! Each piece is compared as the JSON `serde_json` writes for it, item ids included, so
//! every change of content is seen; only `client_metadata`, which no provider caches by, is
//! left out. A change in the order of an object's keys alone would not be seen.

use std::sync::Arc;
use std::sync::Mutex;

use serde_json::Value;
use wiremock::MockServer;

use crate::responses::ResponseMock;
use crate::responses::ResponsesRequest;
use crate::responses::ev_completed_with_cached_tokens;
use crate::responses::mount_response_handler;
use crate::responses::sse;
use crate::responses::sse_response;

/// The pieces of a request in the order a provider caches them: the base instructions
/// (the `instructions` field where a request has one, and the first `input` item, which is
/// where they are sent), each tool definition, then every later `input` item.
pub fn segments(body: &Value) -> Vec<Vec<u8>> {
    let piece = |value: &Value| serde_json::to_vec(value).expect("serialize a request piece");
    let mut out = Vec::new();
    if let Some(instructions) = body.get("instructions").filter(|value| !value.is_null()) {
        out.push(piece(instructions));
    }
    let input = body["input"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if let Some(first) = input.first() {
        out.push(piece(first));
    }
    if let Some(tools) = body["tools"].as_array() {
        out.extend(tools.iter().map(piece));
    }
    out.extend(input.iter().skip(1).map(piece));
    out
}

/// The pieces of a request one after the other.
pub fn flatten(segments: &[Vec<u8>]) -> Vec<u8> {
    segments.concat()
}

/// The bytes of a request body in cached order.
pub fn prefix_bytes(body: &Value) -> Vec<u8> {
    flatten(&segments(body))
}

/// How many leading bytes `a` and `b` have in common.
pub fn common_prefix_len(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// What a request shares with the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shared {
    /// Bytes of the previous request, in cached order.
    pub previous_len: usize,
    /// Leading bytes of the previous request the next one repeats.
    pub common: usize,
}

impl Shared {
    /// Whether the next request starts with the whole previous one.
    pub fn is_whole(&self) -> bool {
        self.common == self.previous_len
    }

    /// The share of the previous request that the next one repeats, from 0 to 1.
    pub fn share(&self) -> f64 {
        self.common as f64 / self.previous_len.max(1) as f64
    }
}

/// Measures what `next` shares with `previous`.
pub fn measure(previous: &Value, next: &Value) -> Shared {
    let previous = prefix_bytes(previous);
    let next = prefix_bytes(next);
    Shared {
        previous_len: previous.len(),
        common: common_prefix_len(&previous, &next),
    }
}

/// Measures what `next` shares with `previous` and prints it as
/// `[prefix] <step>: <shared>/<total> bytes reusable (<share>%)`.
pub fn report(step: &str, previous: &Value, next: &Value) -> Shared {
    let shared = measure(previous, next);
    eprintln!(
        "[prefix] {step}: {}/{} bytes reusable ({:.1}%)",
        shared.common,
        shared.previous_len,
        100.0 * shared.share()
    );
    shared
}

/// The first piece at which `next` stops repeating `previous`, as text for a failure
/// message: its index among the pieces, and both versions cut to `limit` characters.
pub fn first_difference(previous: &Value, next: &Value, limit: usize) -> String {
    let previous = segments(previous);
    let next = segments(next);
    let cut = |piece: Option<&Vec<u8>>| match piece {
        Some(piece) => String::from_utf8_lossy(piece)
            .chars()
            .take(limit)
            .collect::<String>(),
        None => "<nothing>".to_string(),
    };
    let index = previous
        .iter()
        .zip(&next)
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| previous.len().min(next.len()));
    format!(
        "piece {index} of {} differs\n  before: {}\n  after:  {}",
        previous.len(),
        cut(previous.get(index)),
        cut(next.get(index))
    )
}

/// Bytes counted as one token by [`mount_prefix_cache`].
pub const BYTES_PER_TOKEN: usize = 4;

/// Mounts a mock provider with a prompt cache: request `n` is answered with the events of
/// `responses[n]` and then a completion whose usage says how much of the request an earlier
/// request of this mock already began with (`input_tokens_details.cached_tokens`, at
/// [`BYTES_PER_TOKEN`] bytes a token). A request past the end of `responses` gets the
/// completion alone, so that a test can still report what it saw.
pub async fn mount_prefix_cache(server: &MockServer, responses: Vec<Vec<Value>>) -> ResponseMock {
    let seen: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
    mount_response_handler(server, move |request: ResponsesRequest| {
        let bytes = prefix_bytes(&request.body_json());
        let mut seen = seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let cached = seen
            .iter()
            .map(|earlier| common_prefix_len(earlier, &bytes))
            .max()
            .unwrap_or(0);
        let index = seen.len();
        let mut events = responses.get(index).cloned().unwrap_or_default();
        events.push(ev_completed_with_cached_tokens(
            &format!("resp-{index}"),
            i64::try_from(bytes.len() / BYTES_PER_TOKEN).unwrap_or(i64::MAX),
            i64::try_from(cached / BYTES_PER_TOKEN).unwrap_or(i64::MAX),
        ));
        seen.push(bytes);
        sse_response(sse(events))
    })
    .await
}
