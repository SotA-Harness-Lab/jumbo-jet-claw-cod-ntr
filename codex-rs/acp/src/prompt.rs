// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The content blocks of `session/prompt` as the input of a turn.

use crate::jsonrpc::RpcError;
use agent_client_protocol_schema::v1 as acp;
use codex_app_server_protocol::ImageReference;
use codex_app_server_protocol::UserInput;

fn text(text: String) -> UserInput {
    UserInput::Text {
        text,
        text_elements: Vec::new(),
    }
}

/// Turn input for the blocks of a prompt. Text and images pass through; a resource link
/// becomes a Markdown link, an embedded text resource a link followed by its text. Audio and
/// embedded binary resources are refused, as the capabilities of `initialize` say.
pub(crate) fn user_input(blocks: &[acp::ContentBlock]) -> Result<Vec<UserInput>, RpcError> {
    let mut input = Vec::new();
    for block in blocks {
        match block {
            acp::ContentBlock::Text(content) => input.push(text(content.text.clone())),
            acp::ContentBlock::Image(image) => input.push(UserInput::Image {
                image: ImageReference::Inline {
                    url: format!("data:{};base64,{}", image.mime_type, image.data).into(),
                },
                detail: None,
            }),
            acp::ContentBlock::ResourceLink(link) => {
                input.push(text(format!("[@{}]({})", link.name, link.uri)));
            }
            acp::ContentBlock::Resource(resource) => match &resource.resource {
                acp::EmbeddedResourceResource::TextResourceContents(contents) => {
                    input.push(text(format!(
                        "[@{name}]({uri})\n<context ref=\"{uri}\">\n{text}\n</context>",
                        name = resource_name(&contents.uri),
                        uri = contents.uri,
                        text = contents.text,
                    )));
                }
                _ => {
                    return Err(RpcError::invalid_params(
                        "embedded binary resources are not supported in a prompt",
                    ));
                }
            },
            acp::ContentBlock::Audio(_) => {
                return Err(RpcError::invalid_params(
                    "audio is not supported in a prompt",
                ));
            }
            _ => {
                return Err(RpcError::invalid_params(
                    "unsupported content block in a prompt",
                ));
            }
        }
    }
    Ok(input)
}

/// The last path segment of a URI, to name a resource by.
fn resource_name(uri: &str) -> &str {
    uri.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(uri)
}

/// The plain text of a prompt, blocks joined by newlines. Used where a prompt answers a
/// question instead of starting a turn.
pub(crate) fn plain_text(blocks: &[acp::ContentBlock]) -> String {
    blocks
        .iter()
        .filter_map(|block| match block {
            acp::ContentBlock::Text(content) => Some(content.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
