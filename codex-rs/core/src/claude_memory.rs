// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! Claude Code compatibility: the auto memory Claude Code keeps for a project. Codex finds
//! it where Claude Code does, shows the model Claude Code's instructions for writing it,
//! and lets the sandbox write there, so that both tools share one memory.

use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::Mutex;

use codex_claude_compat::CLAUDE_DIR;
use codex_claude_compat::FileSource;
use codex_claude_compat::LocalFiles;
use codex_protocol::models::PermissionProfile;
use codex_protocol::models::SandboxEnforcement;
use codex_protocol::permissions::FileSystemSandboxPolicy;
use codex_protocol::permissions::NetworkSandboxPolicy;
use codex_utils_absolute_path::AbsolutePathBuf;
use serde_json::Value;

/// The auto memory of a project, when Claude Code would keep one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClaudeAutoMemory {
    /// The memory directory; its index is `MEMORY.md` in it.
    pub(crate) dir: PathBuf,
    /// Claude Code's instructions for writing the memory, with `dir` filled in.
    pub(crate) instructions: String,
}

/// The auto memory of a session in `cwd`, decided from the Claude Code settings of
/// `home_dir` and `cwd` and from the environment (`process_env`, under the `env` of the
/// settings, which Claude Code applies over its own environment). `None` when Claude Code
/// has auto memory turned off, or when no Claude Code configuration directory can be found.
///
/// In a project that is not trusted, the project's own settings files can still turn the
/// memory off, but neither their `env` nor their `autoMemoryDirectory` is taken: both can
/// name the directory, which is made writable, and they come with the repository.
pub(crate) async fn claude_auto_memory_for(
    source: &dyn FileSource,
    cwd: &Path,
    home_dir: Option<&Path>,
    process_env: &(dyn Fn(&str) -> Option<String> + Sync),
    project_trusted: bool,
) -> Option<ClaudeAutoMemory> {
    let settings = MemorySettings::read(cwd, home_dir, process_env, project_trusted)?;
    let env = |name: &str| settings.env(process_env, name);
    // A project's shared settings never move the memory: a repository could otherwise
    // have Codex write wherever it names.
    let no_settings: &[Value] = &[];
    let trusted_settings = settings
        .user
        .iter()
        .chain(if project_trusted {
            settings.local.as_slice()
        } else {
            no_settings
        })
        .collect::<Vec<&Value>>();
    let dir = match codex_claude_compat::auto_memory_dir_override(&trusted_settings, home_dir, &env)
    {
        Some(dir) => dir,
        None => {
            let base_dir = codex_claude_compat::auto_memory_base_dir(&settings.claude_home, &env);
            let name = settings
                .config_dir
                .as_ref()
                .filter(|dir| !dir.is_empty())
                .and_then(|_| process_env("CLAUDE_CODE_PROJECT_DIR_NAME"));
            match name.and_then(|name| codex_claude_compat::named_auto_memory_dir(&base_dir, &name))
            {
                Some(dir) => dir,
                None => {
                    let project_root = codex_claude_compat::auto_memory_project_root(source, cwd)
                        .await
                        .ok()?;
                    codex_claude_compat::auto_memory_dir(&base_dir, &project_root)?
                }
            }
        }
    };
    let instructions = codex_claude_compat::auto_memory_instructions(&dir, &env);
    Some(ClaudeAutoMemory { dir, instructions })
}

/// The memory a Claude Code subagent `agent_type` keeps in `scope` (`memory:` of its
/// definition), for a session in `cwd`: its directory, created if missing, and what its
/// instructions gain, its `MEMORY.md` included. `None` when Claude Code has auto memory
/// turned off, as it then gives no agent a memory.
pub(crate) async fn claude_agent_memory_for(
    source: &dyn FileSource,
    cwd: &Path,
    home_dir: Option<&Path>,
    process_env: &(dyn Fn(&str) -> Option<String> + Sync),
    project_trusted: bool,
    agent_type: &str,
    scope: codex_claude_compat::AgentMemoryScope,
) -> Option<ClaudeAutoMemory> {
    let settings = MemorySettings::read(cwd, home_dir, process_env, project_trusted)?;
    let env = |name: &str| settings.env(process_env, name);
    let project_root = codex_claude_compat::auto_memory_project_root(source, cwd)
        .await
        .unwrap_or_else(|_| cwd.to_path_buf());
    let dir = codex_claude_compat::agent_memory_dir(
        scope,
        agent_type,
        &settings.claude_home,
        cwd,
        &project_root,
        &env,
    )?;
    if let Err(err) = tokio::fs::create_dir_all(&dir).await {
        // The model's own write will show the real error.
        tracing::debug!(
            "failed to create the memory directory {} of agent {agent_type}: {err}",
            dir.display()
        );
    }
    let index = source.read(&dir.join("MEMORY.md")).await.ok().flatten();
    let instructions =
        codex_claude_compat::agent_memory_instructions(scope, &dir, index.as_deref(), &env);
    Some(ClaudeAutoMemory { dir, instructions })
}

/// The Claude Code settings that decide a memory: whether it is on, where its default
/// directories are and the `env` the settings give.
struct MemorySettings {
    claude_home: PathBuf,
    /// `CLAUDE_CONFIG_DIR` as the process has it.
    config_dir: Option<String>,
    user: Option<Value>,
    local: Vec<Value>,
    /// The `env` of the settings taken (the user's only, in a project that is not trusted).
    env: HashMap<String, String>,
}

impl MemorySettings {
    /// `None` when Claude Code has auto memory turned off, or when no Claude Code
    /// configuration directory can be found.
    fn read(
        cwd: &Path,
        home_dir: Option<&Path>,
        process_env: &(dyn Fn(&str) -> Option<String> + Sync),
        project_trusted: bool,
    ) -> Option<Self> {
        let config_dir = process_env(codex_claude_compat::CLAUDE_CONFIG_DIR_ENV);
        let claude_home = codex_claude_compat::user_config_dir_for(
            home_dir,
            config_dir.as_deref().map(std::ffi::OsStr::new),
        )?;
        let user = read_settings(&claude_home.join("settings.json"));
        let dot_claude = cwd.join(CLAUDE_DIR);
        // In the home directory, `.claude` is the user's own configuration.
        // The local files are the one in `cwd` and the one at the repository's root.
        let (project, local) = if dot_claude == claude_home || home_dir == Some(cwd) {
            (None, Vec::new())
        } else {
            (
                read_settings(&dot_claude.join("settings.json")),
                codex_claude_compat::local_settings_paths(cwd, home_dir)
                    .into_iter()
                    .filter_map(|path| read_settings(&path))
                    .collect::<Vec<Value>>(),
            )
        };
        let settings = user
            .iter()
            .chain(&project)
            .chain(&local)
            .collect::<Vec<&Value>>();
        let mut settings_env = HashMap::new();
        let env_settings = if project_trusted {
            settings.clone()
        } else {
            user.iter().collect()
        };
        for settings in env_settings {
            settings_env.extend(codex_claude_compat::settings_env(settings));
        }
        let env = |name: &str| {
            settings_env
                .get(name)
                .cloned()
                .or_else(|| process_env(name))
        };
        if !codex_claude_compat::auto_memory_enabled(&settings, &env) {
            return None;
        }
        Some(Self {
            claude_home,
            config_dir,
            user,
            local,
            env: settings_env,
        })
    }

    /// A variable as Claude Code sees it: the settings' `env` over `process_env`.
    fn env(
        &self,
        process_env: &(dyn Fn(&str) -> Option<String> + Sync),
        name: &str,
    ) -> Option<String> {
        self.env.get(name).cloned().or_else(|| process_env(name))
    }
}

/// [`claude_auto_memory_for`] in a trusted project.
#[cfg(test)]
pub(crate) async fn claude_auto_memory(
    source: &dyn FileSource,
    cwd: &Path,
    home_dir: Option<&Path>,
    process_env: &(dyn Fn(&str) -> Option<String> + Sync),
) -> Option<ClaudeAutoMemory> {
    claude_auto_memory_for(
        source,
        cwd,
        home_dir,
        process_env,
        /*project_trusted*/ true,
    )
    .await
}

/// The auto memory directory of a local session in `cwd`, created if missing, as Claude
/// Code creates it at the start of every session (its instructions tell the model the
/// directory exists). `None` when Claude Code compatibility or auto memory is off.
pub(crate) async fn local_auto_memory_dir(
    cwd: &Path,
    project_trusted: bool,
) -> Option<AbsolutePathBuf> {
    // Unit tests never read the real home directory's Claude Code settings.
    if cfg!(test) || !codex_claude_compat::enabled() {
        return None;
    }
    let dir = find_local_auto_memory_dir(cwd, project_trusted).await;
    if let Ok(mut known) = KNOWN_DIRS.lock() {
        known.insert(cwd.to_path_buf(), dir.clone());
    }
    dir
}

/// Whether Claude Code keeps auto memory for a local session in `cwd`, which decides too
/// whether its subagents have a memory of their own. `false` when Claude Code compatibility
/// is off, and in unit tests.
pub(crate) fn local_auto_memory_enabled(cwd: &Path, project_trusted: bool) -> bool {
    // Unit tests never read the real home directory's Claude Code settings.
    if cfg!(test) || !codex_claude_compat::enabled() {
        return false;
    }
    let home_dir = dirs::home_dir();
    MemorySettings::read(cwd, home_dir.as_deref(), &process_env, project_trusted).is_some()
}

/// The auto memory directory last found for each working directory, so that a permission
/// profile chosen during a session, which is applied without reading any file, can make it
/// writable too. Sessions in one directory read the same settings, so they share an entry.
static KNOWN_DIRS: LazyLock<Mutex<HashMap<PathBuf, Option<AbsolutePathBuf>>>> =
    LazyLock::new(Mutex::default);

/// The auto memory directory [`local_auto_memory_dir`] last found for `cwd`; `None` when there
/// was none, or when it was never looked for (a project that is not trusted).
pub(crate) fn known_auto_memory_dir(cwd: &Path) -> Option<AbsolutePathBuf> {
    KNOWN_DIRS.lock().ok()?.get(cwd).cloned().flatten()
}

async fn find_local_auto_memory_dir(cwd: &Path, project_trusted: bool) -> Option<AbsolutePathBuf> {
    let home_dir = dirs::home_dir();
    let memory = claude_auto_memory_for(
        &LocalFiles,
        cwd,
        home_dir.as_deref(),
        &process_env,
        project_trusted,
    )
    .await?;
    if let Err(err) = tokio::fs::create_dir_all(&memory.dir).await {
        // The model's own write will show the real error.
        tracing::debug!(
            "failed to create Claude Code memory directory \"{}\": {err}",
            memory.dir.display()
        );
    }
    AbsolutePathBuf::from_absolute_path_checked(&memory.dir).ok()
}

/// `policy` with `memory_dir` writable too, when `policy` lets the session write its
/// working directory `cwd` but not the whole disk: the memory is outside the workspace,
/// and Claude Code lets itself write it without asking. `None` when nothing changes.
pub(crate) fn with_writable_memory_dir(
    policy: &FileSystemSandboxPolicy,
    cwd: &Path,
    memory_dir: &AbsolutePathBuf,
) -> Option<FileSystemSandboxPolicy> {
    if policy.has_full_disk_write_access()
        || !policy.can_write_local_path_with_cwd(cwd, cwd)
        || policy.can_write_local_path_with_cwd(memory_dir.as_path(), cwd)
    {
        return None;
    }
    Some(
        policy
            .clone()
            .with_additional_writable_roots(cwd, std::slice::from_ref(memory_dir)),
    )
}

/// `profile` with `memory_dir` writable too, as [`with_writable_memory_dir`] decides; `None`
/// when nothing changes. Applied to the profile a session starts with and to each one it is
/// given later (`/permissions`), so that the memory stays writable as Claude Code keeps it.
pub(crate) fn profile_with_writable_memory_dir(
    profile: &PermissionProfile,
    cwd: &Path,
    memory_dir: &AbsolutePathBuf,
) -> Option<PermissionProfile> {
    permissions_with_writable_memory_dir(
        profile.enforcement(),
        &profile.file_system_sandbox_policy(),
        profile.network_sandbox_policy(),
        cwd,
        memory_dir,
    )
}

/// [`profile_with_writable_memory_dir`] for a profile still in its parts.
pub(crate) fn permissions_with_writable_memory_dir(
    enforcement: SandboxEnforcement,
    file_system: &FileSystemSandboxPolicy,
    network: NetworkSandboxPolicy,
    cwd: &Path,
    memory_dir: &AbsolutePathBuf,
) -> Option<PermissionProfile> {
    let policy = with_writable_memory_dir(file_system, cwd, memory_dir)?;
    Some(
        PermissionProfile::from_runtime_permissions_with_enforcement(enforcement, &policy, network),
    )
}

/// The process environment, for [`claude_auto_memory`].
pub(crate) fn process_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn read_settings(path: &Path) -> Option<Value> {
    match codex_claude_compat::read_settings(path) {
        Ok(settings) => settings,
        Err(err) => {
            tracing::warn!(
                "failed to read Claude Code settings \"{}\": {err}",
                path.display()
            );
            None
        }
    }
}

#[cfg(test)]
#[path = "claude_memory_tests.rs"]
mod tests;
