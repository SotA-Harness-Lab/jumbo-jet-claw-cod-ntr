// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: read Claude Code skill frontmatter, also after a byte order mark

use serde::Deserialize;
use thiserror::Error;

const MAX_NAME_LEN: usize = 64;

#[derive(Debug, Default, Deserialize)]
struct SkillFrontmatter {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    metadata: SkillFrontmatterMetadata,
    /// Claude Code's way of keeping a skill out of the model's hands: it is listed for
    /// the user only and runs when the user names it.
    #[serde(default, rename = "disable-model-invocation")]
    disable_model_invocation: Option<serde_yaml::Value>,
    /// Claude Code lists this after the description, as a hint of when the skill applies.
    #[serde(default)]
    when_to_use: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct SkillFrontmatterMetadata {
    #[serde(default, rename = "short-description")]
    short_description: Option<String>,
}

/// Validated metadata parsed from a `SKILL.md` frontmatter block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSkillFrontmatter {
    pub name: String,
    pub description: String,
    pub short_description: Option<String>,
    /// Whether the frontmatter sets `disable-model-invocation: true`.
    pub disable_model_invocation: bool,
}

impl ParsedSkillFrontmatter {
    /// Folds `disable-model-invocation` into the policy read from the skill's metadata
    /// file. An explicit `allow_implicit_invocation` there wins over the frontmatter.
    pub fn policy_with_frontmatter(
        disable_model_invocation: bool,
        policy: Option<crate::model::SkillPolicy>,
    ) -> Option<crate::model::SkillPolicy> {
        if !disable_model_invocation {
            return policy;
        }
        let mut policy = policy.unwrap_or_default();
        policy.allow_implicit_invocation.get_or_insert(false);
        Some(policy)
    }
}

/// Error produced while parsing or validating `SKILL.md` metadata.
#[derive(Debug, Error)]
pub enum SkillParseError {
    #[error("missing YAML frontmatter delimited by ---")]
    MissingFrontmatter,
    #[error("invalid YAML: {0}")]
    InvalidYaml(#[source] serde_yaml::Error),
    #[error("missing field `{0}`")]
    MissingField(&'static str),
    #[error("invalid {field}: {reason}")]
    InvalidField { field: &'static str, reason: String },
}

/// Parses and validates the metadata frontmatter from `SKILL.md` contents.
pub fn parse_skill_frontmatter_metadata(
    contents: &str,
    default_name: impl FnOnce() -> String,
) -> Result<ParsedSkillFrontmatter, SkillParseError> {
    parse_skill_metadata(contents, default_name, /*fallback_description*/ None)
}

/// Claude Code skills and commands can be plain Markdown or have an empty description.
pub fn parse_claude_skill_frontmatter_metadata(
    contents: &str,
    default_name: impl FnOnce() -> String,
    fallback_description: &str,
) -> Result<ParsedSkillFrontmatter, SkillParseError> {
    parse_skill_metadata(contents, default_name, Some(fallback_description))
}

fn parse_skill_metadata(
    contents: &str,
    default_name: impl FnOnce() -> String,
    fallback_description: Option<&str>,
) -> Result<ParsedSkillFrontmatter, SkillParseError> {
    // A file saved with a UTF-8 byte order mark still starts with its frontmatter, as
    // Claude Code reads it.
    let contents = contents.strip_prefix('\u{feff}').unwrap_or(contents);
    let (parsed, body) = match extract_frontmatter(contents) {
        Some(frontmatter) if fallback_description.is_some() && frontmatter.trim().is_empty() => (
            SkillFrontmatter::default(),
            body_after_frontmatter(contents).unwrap_or_default(),
        ),
        Some(frontmatter) => (
            parse_skill_frontmatter(&frontmatter)?,
            body_after_frontmatter(contents).unwrap_or_default(),
        ),
        None if fallback_description.is_some() => {
            let body = body_after_frontmatter(contents);
            if body.is_none()
                && contents
                    .lines()
                    .next()
                    .is_some_and(|line| line.trim() == "---")
            {
                return Err(SkillParseError::MissingFrontmatter);
            }
            (SkillFrontmatter::default(), body.unwrap_or(contents))
        }
        None => return Err(SkillParseError::MissingFrontmatter),
    };

    let name = parsed
        .name
        .as_deref()
        .map(sanitize_single_line)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(default_name);
    // Claude Code skills may leave the description out: the first line of the body then
    // stands in for it.
    let description = parsed
        .description
        .as_deref()
        .map(sanitize_single_line)
        .filter(|value| !value.is_empty())
        .or_else(|| description_from_body(body))
        .unwrap_or_default();
    let description = match parsed
        .when_to_use
        .as_deref()
        .map(sanitize_single_line)
        .filter(|value| !value.is_empty())
    {
        Some(when_to_use) if !description.is_empty() => format!("{description} - {when_to_use}"),
        Some(when_to_use) => when_to_use,
        None => description,
    };
    let short_description = parsed
        .metadata
        .short_description
        .as_deref()
        .map(sanitize_single_line)
        .filter(|value| !value.is_empty());

    validate_len(&name, MAX_NAME_LEN, "name")?;
    let description = if description.is_empty() {
        fallback_description
            .ok_or(SkillParseError::MissingField("description"))?
            .to_string()
    } else {
        description
    };

    Ok(ParsedSkillFrontmatter {
        name,
        description,
        short_description,
        // Claude Code takes `true`, `yes`, `on` and `1` in any case, as a boolean, a number or
        // a string (newer versions, 2.1.218).
        disable_model_invocation: match parsed.disable_model_invocation {
            Some(serde_yaml::Value::Bool(value)) => value,
            Some(serde_yaml::Value::Number(value)) => value.as_i64() == Some(1),
            Some(serde_yaml::Value::String(value)) => matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "true" | "yes" | "on" | "1"
            ),
            _ => false,
        },
    })
}

fn parse_skill_frontmatter(frontmatter: &str) -> Result<SkillFrontmatter, SkillParseError> {
    match serde_yaml::from_str(frontmatter) {
        Ok(parsed) => Ok(parsed),
        Err(original_error) => match repair_frontmatter_scalar_fields(frontmatter) {
            // Some third-party skills use prose like `description: Build for AWS: ECS`
            // or `argument-hint: <duration: e.g. 7d>`. Keep the repair line-oriented
            // so unrelated invalid YAML still surfaces.
            Some(repaired_frontmatter) => {
                serde_yaml::from_str(&repaired_frontmatter).map_err(|_| original_error)
            }
            None => Err(original_error),
        },
    }
    .map_err(SkillParseError::InvalidYaml)
}

const BODY_DESCRIPTION_MAX_CHARS: usize = 100;

/// The first non-empty line of the body, without heading marks, cut to a short length.
fn description_from_body(body: &str) -> Option<String> {
    let line = body
        .lines()
        .map(|line| line.trim().trim_start_matches('#').trim())
        .find(|line| !line.is_empty())?;
    let line = sanitize_single_line(line);
    if line.chars().count() <= BODY_DESCRIPTION_MAX_CHARS {
        return Some(line);
    }
    let cut = line
        .chars()
        .take(BODY_DESCRIPTION_MAX_CHARS - 3)
        .collect::<String>();
    Some(format!("{cut}..."))
}

fn body_after_frontmatter(contents: &str) -> Option<&str> {
    let mut lines = contents.split_inclusive('\n');
    let mut offset = lines.next().filter(|line| line.trim() == "---")?.len();
    for line in lines {
        offset += line.len();
        if line.trim() == "---" {
            return Some(&contents[offset..]);
        }
    }
    None
}

fn sanitize_single_line(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn repair_frontmatter_scalar_fields(frontmatter: &str) -> Option<String> {
    let mut changed = false;
    let mut block_scalar_indent: Option<usize> = None;
    let mut repaired_lines = Vec::new();
    for line in frontmatter.lines() {
        let indent = line
            .chars()
            .take_while(|character| *character == ' ')
            .count();
        if let Some(block_indent) = block_scalar_indent {
            if line.trim().is_empty() || indent > block_indent {
                repaired_lines.push(line.to_string());
                continue;
            }
            block_scalar_indent = None;
        }

        let Some((key, value)) = line.split_once(':') else {
            repaired_lines.push(line.to_string());
            continue;
        };
        if key.trim().is_empty() || !value.chars().next().is_none_or(char::is_whitespace) {
            repaired_lines.push(line.to_string());
            continue;
        }

        let trimmed_start = value.trim_start();
        let leading_whitespace = &value[..value.len() - trimmed_start.len()];
        let mut scalar = trimmed_start;
        let mut comment = "";
        for (index, character) in trimmed_start.char_indices() {
            if character == '#'
                && (index == 0
                    || trimmed_start[..index]
                        .chars()
                        .next_back()
                        .is_some_and(char::is_whitespace))
            {
                let comment_start = trimmed_start[..index].trim_end().len();
                scalar = &trimmed_start[..comment_start];
                comment = &trimmed_start[comment_start..];
                break;
            }
        }

        let scalar = scalar.trim_end();
        let Some(first_char) = scalar.chars().next() else {
            repaired_lines.push(line.to_string());
            continue;
        };
        if matches!(first_char, '|' | '>') {
            block_scalar_indent = Some(indent);
            repaired_lines.push(line.to_string());
            continue;
        }
        if matches!(first_char, '\'' | '"') {
            repaired_lines.push(line.to_string());
            continue;
        }
        let mut has_colon_separator = false;
        let mut chars = scalar.chars().peekable();
        while let Some(character) = chars.next() {
            if character == ':'
                && matches!(chars.peek(), Some(next_character) if next_character.is_whitespace())
            {
                has_colon_separator = true;
                break;
            }
        }
        let invalid_flow_like_scalar = matches!(first_char, '[' | '{' | '@' | '`')
            && serde_yaml::from_str::<serde_yaml::Value>(scalar).is_err();
        if !has_colon_separator && !invalid_flow_like_scalar {
            repaired_lines.push(line.to_string());
            continue;
        }

        let quoted_scalar = format!("'{}'", scalar.replace('\'', "''"));
        repaired_lines.push(format!(
            "{key}:{leading_whitespace}{quoted_scalar}{comment}"
        ));
        changed = true;
    }
    changed.then(|| repaired_lines.join("\n"))
}

fn validate_len(
    value: &str,
    max_len: usize,
    field_name: &'static str,
) -> Result<(), SkillParseError> {
    if value.is_empty() {
        return Err(SkillParseError::MissingField(field_name));
    }
    if value.chars().count() > max_len {
        return Err(SkillParseError::InvalidField {
            field: field_name,
            reason: format!("exceeds maximum length of {max_len} characters"),
        });
    }
    Ok(())
}

fn extract_frontmatter(contents: &str) -> Option<String> {
    let mut lines = contents.lines();
    if !matches!(lines.next(), Some(line) if line.trim() == "---") {
        return None;
    }

    let mut frontmatter_lines = Vec::new();
    let mut found_closing = false;
    for line in lines.by_ref() {
        if line.trim() == "---" {
            found_closing = true;
            break;
        }
        frontmatter_lines.push(line);
    }

    if frontmatter_lines.is_empty() || !found_closing {
        return None;
    }

    Some(frontmatter_lines.join("\n"))
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod tests;
