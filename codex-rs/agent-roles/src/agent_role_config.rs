// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: read Claude Code's configuration in place; added Claude Code's tool set; load Claude Code plugins;
// follow more of Claude Code's behaviour

use codex_config::config_toml::ConfigToml;
use codex_utils_absolute_path::AbsolutePathBufGuard;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;
use toml::Value as TomlValue;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentRoleConfig {
    /// Human-facing role documentation used in spawn tool guidance.
    /// Required for loaded user-defined roles after deprecated/new metadata precedence resolves.
    pub description: Option<String>,
    /// Path to a role-specific config layer.
    pub config_file: Option<PathBuf>,
    /// Candidate nicknames for agents spawned with this role.
    pub nickname_candidates: Option<Vec<String>>,
}

#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
struct RawAgentRoleFileToml {
    name: Option<String>,
    description: Option<String>,
    nickname_candidates: Option<Vec<String>>,
    #[serde(flatten)]
    config: ConfigToml,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedAgentRoleFile {
    pub role_name: String,
    pub description: Option<String>,
    pub nickname_candidates: Option<Vec<String>>,
    pub config: TomlValue,
}

/// The error of a Markdown file that is not a Claude Code subagent (no frontmatter, no
/// `name` or `description`, or no body), such as notes kept beside the agents.
#[derive(Debug)]
struct NotASubagent(String);

impl std::fmt::Display for NotASubagent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for NotASubagent {}

/// Whether `err` says a Markdown file is not a Claude Code subagent.
pub(crate) fn is_not_a_subagent(err: &std::io::Error) -> bool {
    matches!(err.get_ref(), Some(inner) if inner.is::<NotASubagent>())
}

pub fn parse_agent_role_file_contents(
    contents: &str,
    role_file_label: &Path,
    config_base_dir: &Path,
    role_name_hint: Option<&str>,
) -> std::io::Result<ResolvedAgentRoleFile> {
    // A Claude Code subagent (`.md`) is read as the role file it amounts to.
    let converted;
    let is_subagent = role_file_label
        .extension()
        .is_some_and(|extension| extension == "md");
    let contents = if is_subagent {
        converted = claude_subagent_role_toml(contents, role_file_label).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                NotASubagent(format!(
                    "Claude Code subagent at {} needs a `name`, a `description` and a body",
                    role_file_label.display()
                )),
            )
        })?;
        converted.as_str()
    } else {
        contents
    };
    let role_file_toml: TomlValue = toml::from_str(contents).map_err(|err| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "failed to parse agent role file at {}: {err}",
                role_file_label.display()
            ),
        )
    })?;
    let _guard = AbsolutePathBufGuard::new(config_base_dir);
    let parsed: RawAgentRoleFileToml = role_file_toml.clone().try_into().map_err(|err| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "failed to deserialize agent role file at {}: {err}",
                role_file_label.display()
            ),
        )
    })?;
    let description = normalize_agent_role_description(
        &format!("agent role file {}.description", role_file_label.display()),
        parsed.description.as_deref(),
    )?;
    validate_agent_role_file_developer_instructions(
        role_file_label,
        parsed.config.developer_instructions.as_deref(),
        // A subagent with an empty body has no instructions of its own.
        role_name_hint.is_none() && !is_subagent,
    )?;

    let role_name = parsed
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| role_name_hint.map(ToOwned::to_owned))
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "agent role file at {} must define a non-empty `name`",
                    role_file_label.display()
                ),
            )
        })?;

    let nickname_candidates = normalize_agent_role_nickname_candidates(
        &format!(
            "agent role file {}.nickname_candidates",
            role_file_label.display()
        ),
        parsed.nickname_candidates.as_deref(),
    )?;

    let mut config = role_file_toml;
    let Some(config_table) = config.as_table_mut() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "agent role file at {} must contain a TOML table",
                role_file_label.display()
            ),
        ));
    };
    config_table.remove("name");
    config_table.remove("description");
    config_table.remove("nickname_candidates");

    Ok(ResolvedAgentRoleFile {
        role_name,
        description,
        nickname_candidates,
        config,
    })
}

pub(crate) fn normalize_agent_role_description(
    field_label: &str,
    description: Option<&str>,
) -> std::io::Result<Option<String>> {
    match description.map(str::trim) {
        Some("") => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{field_label} cannot be blank"),
        )),
        Some(description) => Ok(Some(description.to_string())),
        None => Ok(None),
    }
}

fn validate_agent_role_file_developer_instructions(
    role_file_label: &Path,
    developer_instructions: Option<&str>,
    require_present: bool,
) -> std::io::Result<()> {
    match developer_instructions.map(str::trim) {
        Some("") => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "agent role file at {}.developer_instructions cannot be blank",
                role_file_label.display()
            ),
        )),
        Some(_) => Ok(()),
        None if require_present => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "agent role file at {} must define `developer_instructions`",
                role_file_label.display()
            ),
        )),
        None => Ok(()),
    }
}

pub(crate) fn normalize_agent_role_nickname_candidates(
    field_label: &str,
    nickname_candidates: Option<&[String]>,
) -> std::io::Result<Option<Vec<String>>> {
    let Some(nickname_candidates) = nickname_candidates else {
        return Ok(None);
    };

    if nickname_candidates.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{field_label} must contain at least one name"),
        ));
    }

    let mut normalized_candidates = Vec::with_capacity(nickname_candidates.len());
    let mut seen_candidates = BTreeSet::new();

    for nickname in nickname_candidates {
        let normalized_nickname = nickname.trim();
        if normalized_nickname.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{field_label} cannot contain blank names"),
            ));
        }

        if !seen_candidates.insert(normalized_nickname.to_owned()) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{field_label} cannot contain duplicates"),
            ));
        }

        if !normalized_nickname
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "{field_label} may only contain ASCII letters, digits, spaces, hyphens, and underscores"
                ),
            ));
        }

        normalized_candidates.push(normalized_nickname.to_owned());
    }

    Ok(Some(normalized_candidates))
}

/// The role file a Claude Code subagent amounts to: its name and description, its body (when
/// it has one) as developer instructions, its `effort` as the reasoning effort and its `autoCompactWindow` as
/// the auto-compaction limit. Model and the other
/// Claude Code fields have no Codex counterpart and are left out. `tools` and
/// `disallowedTools` are not part of the role: with the Claude tool set on, the Claude tool layer
/// reads them from the role's file when it builds the spawned agent's tools.
fn claude_subagent_role_toml(contents: &str, path: &Path) -> Option<String> {
    let subagent = codex_claude_compat::parse_subagent_at(contents, path)?;
    let mut table = toml::map::Map::new();
    table.insert("name".to_string(), TomlValue::String(subagent.name));
    table.insert(
        "description".to_string(),
        TomlValue::String(subagent.description),
    );
    if !subagent.prompt.is_empty() {
        table.insert(
            "developer_instructions".to_string(),
            TomlValue::String(subagent.prompt),
        );
    }
    let effort = match subagent.effort.as_deref() {
        Some(effort @ ("low" | "medium" | "high" | "xhigh")) => Some(effort),
        Some("max") => Some("xhigh"),
        _ => None,
    };
    if let Some(effort) = effort {
        table.insert(
            "model_reasoning_effort".to_string(),
            TomlValue::String(effort.to_string()),
        );
    }
    // Codex compacts at nine tenths of a model's context window, so a window of Claude
    // Code's becomes that limit.
    if let Some(window) = subagent.auto_compact_window
        && let Ok(limit) = i64::try_from(window / 10 * 9)
    {
        table.insert(
            "model_auto_compact_token_limit".to_string(),
            TomlValue::Integer(limit),
        );
    }
    toml::to_string(&TomlValue::Table(table)).ok()
}
