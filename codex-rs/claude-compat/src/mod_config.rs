// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The fork's own settings, kept in `$CODEX_HOME/ccn-config.toml` so that Codex's `config.toml`
//! holds only upstream Codex's settings.
//!
//! ```toml
//! [claude.plugins]
//! enable = ["claude-hud@claude-hud"] # Claude Code plugins used even when found incompatible
//!
//! [hooks.models]                     # Claude models named by `prompt` and `agent` hooks
//! haiku = "gpt-5.5-mini"             # and by subagents, and the Codex model in their place
//!
//! [ui]
//! language = "zh-CN"                 # the TUI's language; the system's when left out
//!
//! [harness]
//! output_limit_continuations = 3     # how often a response cut off at the output limit is continued
//! background_on_timeout = true       # a Bash command past its timeout keeps running in the background
//! spill_long_output = true           # command output too long for the model is kept in a file
//! background_tools = true            # the Monitor, CronCreate, CronList and CronDelete tools
//! file_checkpoints = true            # keep what edits replace, to put files back on a rewind
//! continue_unfinished = 3            # how often a turn that stopped before its work was done goes on
//! unfinished_judge = true            # a model reads the last answer to tell whether work was left
//! unsandboxed_commands = ["sudo"]    # commands that ask to leave the sandbox from the start
//! context_folding = true             # the model folds its history into summaries, reads it back by id
//! git_head_notes = true              # the model is told when the branch or HEAD changed under it
//!
//! [version]                          # the Codex version reported to the service
//! override = "0.171.0"               # set by the user: reported as it is, never updated
//! upstream = "0.171.0"               # kept by the program: the latest official release
//! ```
//!
//! A missing file means the defaults. A file that does not parse is reported as a startup
//! warning and the defaults are used: it never stops Codex from starting. A key or section this
//! program does not know is left alone, with a line in the log: another build of the program,
//! or a later version, may share the file and keep settings of its own there.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use serde::Deserialize;

/// The file's name in `$CODEX_HOME`.
pub const MOD_CONFIG_FILE: &str = "ccn-config.toml";

/// The contents of `ccn-config.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ModConfig {
    /// `[claude]`: how Claude Code's configuration is used.
    pub claude: ClaudeModConfig,
    /// `[hooks]`: how Claude Code's hooks are run.
    pub hooks: HooksModConfig,
    /// `[ui]`: the terminal interface.
    pub ui: UiModConfig,
    /// `[harness]`: how the agent itself works.
    pub harness: HarnessModConfig,
    /// `[version]`: the Codex version reported to the service.
    pub version: VersionModConfig,
}

/// `[harness]` of `ccn-config.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct HarnessModConfig {
    /// `output_limit_continuations`: how many responses in a row, cut off at the output token
    /// limit, are continued before the turn fails as it used to. `0` never continues; 3 when
    /// left out.
    pub output_limit_continuations: Option<u32>,
    /// `background_on_timeout`: whether a `Bash` command that runs into its timeout is left
    /// running in the background, where its output can still be read, in place of being
    /// stopped. On when left out.
    pub background_on_timeout: Option<bool>,
    /// `spill_long_output`: whether the output of a command that is too long to show the
    /// model whole is kept in a file whose place the model is told. On when left out.
    pub spill_long_output: Option<bool>,
    /// `background_tools`: whether the model is offered `Monitor`, to be told what a
    /// long-running command writes, and `CronCreate`, `CronList` and `CronDelete`, to
    /// schedule prompts for itself. On when left out.
    pub background_tools: Option<bool>,
    /// `file_checkpoints`: whether what the agent's edits replace is kept, so that rewinding
    /// the conversation can put the files back. On when left out.
    pub file_checkpoints: Option<bool>,
    /// `continue_unfinished`: how many times in a row a turn that is about to end before its
    /// work is done is sent back to work: one whose last message was commentary (what the
    /// model would do next) with no tool call after it, one whose plan still has steps left,
    /// or one whose last answer `unfinished_judge` finds unfinished. The model is also told,
    /// in its instructions, to carry on to the end rather than stop to say what comes next.
    /// `0` turns all of it off; 3 when left out. A tool call in between starts the count
    /// again.
    pub continue_unfinished: Option<u32>,
    /// `unfinished_judge`: whether the last answer of a turn about to end is read by a model
    /// (the one `[hooks.models]` gives as `default`, or else the session's) to tell whether
    /// it stopped with work left that it could have done itself. On when left out; nothing
    /// is judged while `continue_unfinished` is `0`.
    pub unfinished_judge: Option<bool>,
    /// `unsandboxed_commands`: the commands that cannot work in the sandbox at all. A call
    /// that runs one of them asks to leave the sandbox from the start, in place of failing
    /// inside it first; the approval that takes is the user's, or the reviewer's where
    /// approvals are reviewed automatically. `sudo`, `su` and `doas` when left out; an empty
    /// list turns it off.
    pub unsandboxed_commands: Option<Vec<String>>,
    /// `context_folding`: whether the model is offered the tools that fold stretches of its
    /// history into summaries, search its history and read items of it back by id, also after
    /// a fold or a compaction. On when left out.
    pub context_folding: Option<bool>,
    /// `git_head_notes`: whether the model is told, before its next request, that the branch or
    /// the commit of the checkout it works in changed and no Git command of its own did it.
    /// On when left out.
    pub git_head_notes: Option<bool>,
}

impl HarnessModConfig {
    /// The commands that ask to leave the sandbox from the start.
    pub fn unsandboxed_commands(&self) -> Vec<String> {
        self.unsandboxed_commands.clone().unwrap_or_else(|| {
            ["sudo", "su", "doas"]
                .into_iter()
                .map(str::to_string)
                .collect()
        })
    }
}

/// `[version]` of `ccn-config.toml`: the Codex version this program reports to the service, in
/// place of its own. A build from source has version `0.0.0`, which the service refuses.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct VersionModConfig {
    /// `override`: the version the user wants reported. While it is set, it is reported as it
    /// is and the program does not look for the latest release.
    #[serde(rename = "override")]
    pub override_version: Option<String>,
    /// `upstream`: the latest official Codex release, which the program looks up
    /// and writes here itself. Reported when `override` is not set.
    pub upstream: Option<String>,
}

impl VersionModConfig {
    /// `override`, when it is set to something.
    pub fn configured_override(&self) -> Option<&str> {
        non_empty(self.override_version.as_deref())
    }

    /// `upstream`, when it is set to something.
    pub fn recorded_upstream(&self) -> Option<&str> {
        non_empty(self.upstream.as_deref())
    }

    /// The version to report: `override`, or else `upstream`. `None` leaves the build's own.
    pub fn reported(&self) -> Option<&str> {
        self.configured_override().or(self.recorded_upstream())
    }
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// `[hooks]` of `ccn-config.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct HooksModConfig {
    /// `[hooks.models]`: which Codex model judges a `prompt` or `agent` hook that names a
    /// Claude model, and runs a subagent that names one. See [`HooksModConfig::model_for`].
    pub models: BTreeMap<String, String>,
}

/// The entry of `[hooks.models]` for a handler that names no model, for which Claude Code
/// uses its small, fast one.
pub const DEFAULT_HOOK_MODEL: &str = "default";

impl HooksModConfig {
    /// The Codex model to judge a hook whose handler names the Claude model `model`: the
    /// entry for that very name, or else the longest entry whose name `model` contains, so
    /// that `haiku` covers `claude-haiku-4-5`. A handler without `model` takes the entry
    /// `default`. `None` when no entry fits: the handler's `model` is then ignored and the
    /// session's own model judges.
    pub fn model_for(&self, model: Option<&str>) -> Option<&str> {
        let wanted = model
            .map(str::trim)
            .filter(|model| !model.is_empty())
            .unwrap_or(DEFAULT_HOOK_MODEL)
            .to_ascii_lowercase();
        let entries = self
            .models
            .iter()
            .filter_map(|(name, codex_model)| {
                let name = name.trim().to_ascii_lowercase();
                let codex_model = codex_model.trim();
                (!name.is_empty() && !codex_model.is_empty()).then_some((name, codex_model))
            })
            .collect::<Vec<(String, &str)>>();
        entries
            .iter()
            .find(|(name, _)| *name == wanted)
            .or_else(|| {
                entries
                    .iter()
                    .filter(|(name, _)| {
                        name != DEFAULT_HOOK_MODEL && wanted.contains(name.as_str())
                    })
                    .max_by_key(|(name, _)| name.len())
            })
            .map(|(_, codex_model)| *codex_model)
    }
}

/// `[ui]` of `ccn-config.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct UiModConfig {
    /// `language`: the TUI's language as a BCP 47 tag (`en`, `zh-CN`). When left out, the
    /// system's language is used, and English when the TUI has no translation for it.
    pub language: Option<String>,
}

/// `[claude]` of `ccn-config.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ClaudeModConfig {
    /// `[claude.plugins]`: which of Claude Code's plugins are used.
    pub plugins: ClaudePluginsModConfig,
}

/// `[claude.plugins]` of `ccn-config.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ClaudePluginsModConfig {
    /// `enable`: `<plugin>@<marketplace>` ids used even when found incompatible with Codex.
    pub enable: Vec<String>,
}

impl ModConfig {
    /// Parses the contents of `ccn-config.toml`, leaving out what this program does not know.
    pub fn parse(contents: &str) -> Result<Self, String> {
        Self::parse_with_unknown_keys(contents).map(|(config, _)| config)
    }

    /// Parses the contents of `ccn-config.toml` and names the keys and sections in it that
    /// this program does not know, as dotted paths.
    pub fn parse_with_unknown_keys(contents: &str) -> Result<(Self, Vec<String>), String> {
        let error = |err: toml::de::Error| err.to_string().trim_end().to_string();
        let value = toml::from_str::<toml::Value>(contents).map_err(error)?;
        let mut unknown = Vec::new();
        let config = serde_ignored::deserialize(value, |path| unknown.push(path.to_string()))
            .map_err(error)?;
        // By name, whatever order the sections are read in.
        unknown.sort();
        Ok((config, unknown))
    }

    /// Reads `ccn-config.toml` in `codex_home`: the defaults when it is missing, and the defaults with
    /// a warning when it cannot be read or parsed.
    pub fn load(codex_home: &Path) -> (Self, Option<String>) {
        let path = codex_home.join(MOD_CONFIG_FILE);
        let contents = match std::fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return (Self::default(), None),
            Err(err) => {
                return (
                    Self::default(),
                    Some(format!(
                        "Failed to read \"{}\": {err}; using the defaults",
                        path.display()
                    )),
                );
            }
        };
        match Self::parse_with_unknown_keys(&contents) {
            Ok((config, unknown)) => {
                if !unknown.is_empty() {
                    tracing::warn!(
                        "ignoring settings this program does not know in \"{}\": {}",
                        path.display(),
                        unknown.join(", ")
                    );
                }
                (config, None)
            }
            Err(err) => (
                Self::default(),
                Some(format!(
                    "Ignoring \"{}\", which is not valid: {err}; using the defaults",
                    path.display()
                )),
            ),
        }
    }
}

#[cfg(test)]
#[path = "mod_config_tests.rs"]
mod tests;
