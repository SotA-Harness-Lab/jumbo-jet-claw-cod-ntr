// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed the Windows-only code; removed the Bazel environment allowlist

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use codex_exec_server_protocol::JSONRPCErrorError;
use codex_protocol::models::ManagedFileSystemPermissions;
use codex_protocol::models::PermissionProfile;
use codex_protocol::permissions::FileSystemAccessMode;
use codex_protocol::permissions::FileSystemPath;
use codex_protocol::permissions::FileSystemSpecialPath;
use codex_sandboxing::SandboxCommand;
use codex_sandboxing::SandboxExecRequest;
use codex_sandboxing::SandboxExecutables;
use codex_sandboxing::SandboxManager;
use codex_sandboxing::SandboxTransformRequest;
use codex_utils_path_uri::PathUri;
use codex_utils_pty::Child;
use codex_utils_pty::ChildStdin;
use codex_utils_pty::Command;
#[cfg(target_os = "macos")]
use codex_utils_pty::DescriptorPolicy;
use codex_utils_pty::SpawnFallback;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;

use crate::ExecServerRuntimeOptions;
use crate::FileSystemSandboxContext;
use crate::fs_helper::CODEX_FS_HELPER_ARG1;
use crate::fs_helper::FsHelperPayload;
use crate::fs_helper::FsHelperRequest;
use crate::fs_helper::FsHelperResponse;
use crate::fs_helper_pool::HelperPool;
use crate::rpc::internal_error;
use crate::rpc::invalid_request;

const FS_HELPER_ENV_ALLOWLIST: &[&str] = &["PATH", "TMPDIR", "TMP", "TEMP"];
const MAX_FS_HELPER_STDERR_BYTES: u64 = 4096;

#[derive(Clone)]
pub(crate) struct FileSystemSandboxRunner {
    helpers: Arc<HelperPool>,
    sandbox_manager: SandboxManager,
    runtime_paths: ExecServerRuntimeOptions,
    helper_env: HashMap<String, String>,
}

impl FileSystemSandboxRunner {
    pub(crate) fn new(runtime_paths: ExecServerRuntimeOptions) -> Self {
        let sandbox_manager = SandboxManager::for_file_system_helpers()
            .with_linux_sandbox_pid_namespace(runtime_paths.linux_sandbox_pid_namespace);
        #[cfg(target_os = "macos")]
        let sandbox_manager = sandbox_manager
            .with_allowed_symlinked_codex_home(runtime_paths.allowed_symlinked_codex_home.clone());
        Self {
            helpers: Arc::default(),
            sandbox_manager,
            runtime_paths,
            helper_env: helper_env(),
        }
    }

    #[tracing::instrument(name = "fs.sandbox_request", skip_all)]
    pub(crate) async fn run(
        &self,
        sandbox: &FileSystemSandboxContext,
        request: FsHelperRequest,
    ) -> Result<FsHelperPayload, JSONRPCErrorError> {
        // Use the same read view on cache hits and one-shot fallback. Without writable
        // binds Bubblewrap need not create missing metadata directories to protect them.
        let mut view = Cow::Borrowed(sandbox);
        if cfg!(target_os = "linux")
            && request.is_read_only()
            && !sandbox.use_legacy_landlock
            && can_drop_writable_binds(sandbox).await
            && let PermissionProfile::Managed {
                file_system: ManagedFileSystemPermissions::Restricted { entries, .. },
                ..
            } = &mut view.to_mut().permissions
        {
            for entry in entries {
                if entry.access.can_write() {
                    entry.access = FileSystemAccessMode::Read;
                }
            }
        }
        let command = self.prepare_command(&view).await?;
        let request_json = serde_json::to_vec(&request).map_err(json_error)?;
        if let Some(response) = self
            .helpers
            .try_read(&command, &request, &request_json)
            .await
        {
            return match response {
                FsHelperResponse::Ok(payload) => Ok(payload),
                FsHelperResponse::Error(error) => Err(error),
            };
        }
        run_command(command, request_json).await
    }

    pub(crate) async fn prepare_command(
        &self,
        sandbox: &FileSystemSandboxContext,
    ) -> Result<SandboxExecRequest, JSONRPCErrorError> {
        let command = self.sandbox_command(sandbox)?;
        crate::run_integrity_checks((&command).into()).await;
        Ok(command)
    }

    #[tracing::instrument(
        name = "fs.sandbox_prepare",
        skip_all,
        fields(permission_entries = tracing::field::Empty)
    )]
    fn sandbox_command(
        &self,
        sandbox: &FileSystemSandboxContext,
    ) -> Result<SandboxExecRequest, JSONRPCErrorError> {
        let helper = &self.runtime_paths.codex_self_exe;
        let selection = crate::sandbox_selection::sandbox_selection(sandbox);
        // Requests use absolute paths. Start at the filesystem root even if the policy cwd was
        // removed, handling opaque native paths.
        let helper_cwd = sandbox
            .cwd
            .to_abs_path()
            .map_err(|err| invalid_request(err.to_string()))?
            .ancestors()
            .last()
            .ok_or_else(|| invalid_request("filesystem sandbox cwd has no root".to_string()))?;
        // The Linux binder freezes :tmpdir into the policy before the helper starts at /.
        // Resolve against the executor's current cwd, just as environment/info does.
        let tmpdir_rule = FileSystemPath::Special {
            value: FileSystemSpecialPath::Tmpdir,
        };
        let mut policy_env = self.helper_env.clone();
        let original_tmpdir = if cfg!(target_os = "linux")
            && let Some(tmpdir) = policy_env.get_mut("TMPDIR")
            && !tmpdir.is_empty()
            && Path::new(tmpdir).is_relative()
            && sandbox
                .permissions
                .file_system_sandbox_policy()
                .entries
                .iter()
                .any(|entry| entry.path == tmpdir_rule)
        {
            let directories = crate::EnvironmentInfo::local_temporary_directories();
            if let Some(expected) = &sandbox.temporary_directories
                && *expected != directories
            {
                return Err(invalid_request(
                    "temporary directories do not match the executor".into(),
                ));
            }
            let resolved = directories
                .first()
                .and_then(|uri| uri.to_abs_path().ok())
                .and_then(|path| path.as_path().to_str().map(str::to_owned))
                .ok_or_else(|| {
                    invalid_request("cannot resolve relative TMPDIR on the executor".into())
                })?;
            Some(std::mem::replace(tmpdir, resolved))
        } else {
            None
        };
        let command = SandboxCommand {
            program: helper.as_os_str().to_owned(),
            args: vec![CODEX_FS_HELPER_ARG1.to_string()],
            cwd: PathUri::from_abs_path(&helper_cwd),
            env: policy_env,
            managed_network: None,
            additional_permissions: None,
        };
        let mut request = self
            .sandbox_manager
            .transform(SandboxTransformRequest {
                command,
                permissions: &sandbox.permissions,
                workspace_roots: Some(&sandbox.workspace_roots),
                selection,
                network: Default::default(),
                sandbox_policy_cwd: &sandbox.cwd,
                executables: SandboxExecutables::Executor {
                    codex: helper,
                    linux_sandbox: self.runtime_paths.codex_linux_sandbox_exe.as_ref(),
                    arg0: None,
                },
                use_legacy_landlock: sandbox.use_legacy_landlock,
            })
            .map_err(|err| match err {
                codex_sandboxing::SandboxTransformError::SandboxUnavailable => invalid_request(
                    "filesystem sandbox cannot be enforced on this executor".to_string(),
                ),
                codex_sandboxing::SandboxTransformError::InvalidPolicy(err) => {
                    invalid_request(err.to_string())
                }
                err => invalid_request(format!("failed to prepare fs sandbox: {err}")),
            })?
            .into_command_request()
            .map_err(io_error)?;
        // Only the policy uses the resolved path. Keep the helper's scratch directory unchanged.
        if let Some(tmpdir) = original_tmpdir {
            request.env.insert("TMPDIR".into(), tmpdir);
        }
        request.sandbox_override = sandbox.sandbox_override;
        Ok(request)
    }
}

// Writable binds can reopen a denied subtree, expose host paths under private
// mounts, or bind a symlink's target instead of its logical name.
async fn can_drop_writable_binds(sandbox: &FileSystemSandboxContext) -> bool {
    let policy = sandbox.permissions.file_system_sandbox_policy();
    if !policy.entries.iter().any(|entry| entry.access.can_write())
        || policy.entries.iter().any(|entry| {
            entry.access == FileSystemAccessMode::Deny
                && !matches!(
                    entry.path,
                    FileSystemPath::GlobPattern { .. }
                        | FileSystemPath::Special {
                            value: FileSystemSpecialPath::Root
                        }
                )
        })
    {
        return false;
    }
    let temporary_dirs = crate::EnvironmentInfo::local_temporary_directories();
    let mut context = sandbox.policy_context();
    context.temporary_directories = Some(&temporary_dirs);
    let entries = policy.resolved_entries(&context);
    tokio::task::spawn_blocking(move || {
        entries
            .into_iter()
            .filter(|(_, access)| access.can_write())
            .all(|(uri, _)| {
                let Ok(root) = uri.to_abs_path() else {
                    return false;
                };
                let path = root.as_path();
                if path == Path::new("/") || path.starts_with("/dev") || path.starts_with("/proc") {
                    return false;
                }
                // Missing metadata grants are common. Check the closest existing ancestor.
                for ancestor in path.ancestors() {
                    match ancestor.canonicalize() {
                        Ok(target) => return target == ancestor,
                        Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(_) => return false,
                    }
                }
                false
            })
    })
    .await
    .unwrap_or(false)
}

fn helper_env() -> HashMap<String, String> {
    helper_env_from_vars(std::env::vars_os())
}

fn helper_env_from_vars(
    vars: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> HashMap<String, String> {
    vars.into_iter()
        .filter_map(|(key, value)| {
            let key = key.to_string_lossy();
            helper_env_key_is_allowed(&key)
                .then(|| (key.into_owned(), value.to_string_lossy().into_owned()))
        })
        .collect()
}

fn helper_env_key_is_allowed(key: &str) -> bool {
    FS_HELPER_ENV_ALLOWLIST.contains(&key)
        // CoreFoundation consults this before falling back to user lookup during helper startup.
        || (cfg!(target_os = "macos") && key == "__CF_USER_TEXT_ENCODING")
}

#[tracing::instrument(name = "fs.sandbox_execute", skip_all)]
async fn run_command(
    command: SandboxExecRequest,
    request_json: Vec<u8>,
) -> Result<FsHelperPayload, JSONRPCErrorError> {
    let mut child = spawn_command(command, ChildStdin::Piped)?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| internal_error("failed to open fs sandbox helper stdin".to_string()))?;

    stdin.write_all(&request_json).await.map_err(io_error)?;

    let response = {
        stdin.shutdown().await.map_err(io_error)?;
        drop(stdin);
        wait_for_helper_output(child).await?.stdout
    };

    let response = serde_json::from_slice(&response).map_err(json_error)?;
    match response {
        FsHelperResponse::Ok(payload) => Ok(payload),
        FsHelperResponse::Error(error) => Err(error),
    }
}

pub(crate) async fn read_helper_response(
    stdout: impl tokio::io::AsyncRead + Unpin,
) -> Result<Vec<u8>, JSONRPCErrorError> {
    let mut response = Vec::new();
    let bytes_read = tokio::io::BufReader::new(stdout)
        .read_until(b'\n', &mut response)
        .await
        .map_err(io_error)?;
    if bytes_read == 0 {
        return Err(internal_error(
            "fs sandbox helper closed stdout without responding".to_string(),
        ));
    }
    Ok(response)
}

pub(crate) fn drain_helper_stderr(
    child: &mut Child,
) -> tokio::task::JoinHandle<Result<Vec<u8>, std::io::Error>> {
    let stderr_pipe = child.stderr.take();
    tokio::spawn(async move {
        let mut stderr = Vec::new();
        if let Some(mut stderr_pipe) = stderr_pipe {
            (&mut stderr_pipe)
                .take(MAX_FS_HELPER_STDERR_BYTES)
                .read_to_end(&mut stderr)
                .await?;
            tokio::io::copy(&mut stderr_pipe, &mut tokio::io::sink()).await?;
        }
        Ok::<_, std::io::Error>(stderr)
    })
}

pub(crate) async fn wait_for_helper_output(
    child: Child,
) -> Result<std::process::Output, JSONRPCErrorError> {
    let output = child.wait_with_output().await.map_err(io_error)?;
    if !output.status.success() {
        return Err(internal_error(format!(
            "fs sandbox helper failed with status {status}: {stderr}",
            status = output.status,
            stderr = String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(output)
}

#[tracing::instrument(name = "fs.sandbox_spawn", skip_all)]
pub(crate) fn spawn_command(
    request: SandboxExecRequest,
    stdin: ChildStdin,
) -> Result<Child, JSONRPCErrorError> {
    let Some((program, args)) = request.program_and_args() else {
        return Err(invalid_request("fs sandbox command was empty".to_string()));
    };
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(unix)]
    command.inherit_fds(request.attached_fds.as_slice());
    #[cfg(unix)]
    if let Some(arg0) = request.arg0 {
        command.arg0(arg0);
    }
    // TODO(anp): Keep PathUri through the filesystem helper launch boundary.
    let cwd = request.cwd.to_abs_path().map_err(io_error)?;
    command.current_dir(cwd.as_path());
    let mut env = request.env;
    env.retain(|name, _| !codex_protocol::shell_environment::is_non_inheritable_env_var(name));
    command.envs(env);
    command.stdin(stdin);
    // A helper is a known executable: native launch errors must not retry through fork.
    command.fallback(SpawnFallback::ReturnError);
    // macOS cannot receive passed fds with close-on-exec set atomically.
    #[cfg(target_os = "macos")]
    command.descriptor_policy(DescriptorPolicy::Explicit);
    command.spawn().map_err(io_error)
}

pub(crate) fn io_error(err: std::io::Error) -> JSONRPCErrorError {
    internal_error(err.to_string())
}

fn json_error(err: serde_json::Error) -> JSONRPCErrorError {
    internal_error(format!(
        "failed to encode or decode fs sandbox helper message: {err}"
    ))
}

#[cfg(test)]
mod tests {
    use codex_protocol::sandbox::SandboxOverride;
    use std::collections::HashMap;
    use std::ffi::OsString;

    use codex_protocol::models::PermissionProfile;
    use codex_protocol::permissions::FileSystemAccessMode;
    use codex_protocol::permissions::FileSystemPath;
    use codex_protocol::permissions::FileSystemSandboxEntry;
    use codex_protocol::permissions::FileSystemSandboxPolicy;
    use codex_protocol::permissions::FileSystemSpecialPath;
    use codex_protocol::permissions::NetworkSandboxPolicy;
    use codex_utils_absolute_path::AbsolutePathBuf;
    use codex_utils_path_uri::PathUri;
    use pretty_assertions::assert_eq;

    use crate::ExecServerRuntimeOptions;

    use super::FileSystemSandboxRunner;
    use super::helper_env;
    use super::helper_env_from_vars;
    use super::helper_env_key_is_allowed;

    #[test]
    fn helper_env_carries_only_allowlisted_runtime_vars() {
        let env = helper_env();

        let expected = std::env::vars_os()
            .filter_map(|(key, value)| {
                let key = key.to_string_lossy();
                helper_env_key_is_allowed(&key)
                    .then(|| (key.into_owned(), value.to_string_lossy().into_owned()))
            })
            .collect::<HashMap<_, _>>();

        assert_eq!(env, expected);
    }

    #[test]
    fn helper_env_preserves_path_for_system_bwrap_discovery_without_leaking_secrets() {
        let env = helper_env_from_vars(
            [
                ("PATH", "/usr/bin:/bin"),
                ("TMPDIR", "/tmp/codex"),
                ("TMP", "/tmp"),
                ("TEMP", "/tmp"),
                ("HOME", "/home/user"),
                ("OPENAI_API_KEY", "secret"),
                ("HTTPS_PROXY", "http://proxy.example"),
            ]
            .map(|(key, value)| (OsString::from(key), OsString::from(value))),
        );

        assert_eq!(
            env,
            HashMap::from([
                ("PATH".to_string(), "/usr/bin:/bin".to_string()),
                ("TMPDIR".to_string(), "/tmp/codex".to_string()),
                ("TMP".to_string(), "/tmp".to_string()),
                ("TEMP".to_string(), "/tmp".to_string()),
            ])
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn helper_env_preserves_corefoundation_text_encoding() {
        let env = helper_env_from_vars(
            [
                ("__CF_USER_TEXT_ENCODING", "0x1F6:0x0:0x0"),
                ("HOME", "/Users/test"),
            ]
            .map(|(key, value)| (OsString::from(key), OsString::from(value))),
        );

        assert_eq!(
            env,
            HashMap::from([(
                "__CF_USER_TEXT_ENCODING".to_string(),
                "0x1F6:0x0:0x0".to_string(),
            )])
        );
    }

    #[test]
    fn sandbox_exec_request_carries_helper_env() {
        let Some((path_key, path)) = std::env::vars_os().find(|(key, _)| {
            let key = key.to_string_lossy();
            key == "PATH"
        }) else {
            return;
        };
        let path_key = path_key.to_string_lossy().into_owned();
        let path = path.to_string_lossy().into_owned();
        let codex_self_exe = std::env::current_exe().expect("current exe");
        let runtime_paths =
            ExecServerRuntimeOptions::new(codex_self_exe.clone(), Some(codex_self_exe))
                .expect("runtime paths");
        let runner = FileSystemSandboxRunner::new(runtime_paths);
        let native_cwd = AbsolutePathBuf::current_dir().expect("cwd");
        let cwd = PathUri::from_abs_path(&native_cwd);
        let file_system_policy =
            restricted_policy(vec![path_entry(native_cwd, FileSystemAccessMode::Write)]);
        let sandbox_context = sandbox_context_with_cwd(&file_system_policy, cwd);

        let request = runner
            .sandbox_command(&sandbox_context)
            .expect("sandbox exec request");

        assert_eq!(request.env.get(&path_key), Some(&path));
    }

    #[test]
    fn sandbox_command_rejects_non_native_policy_cwd() {
        #[cfg(unix)]
        let foreign_uri = "file://server/share/checkout";
        let cwd = PathUri::parse(foreign_uri).expect("valid foreign URI");
        let sandbox = sandbox_context_with_cwd(&FileSystemSandboxPolicy::read_only(), cwd.clone());
        let paths = ExecServerRuntimeOptions::new(
            std::env::current_exe().expect("current executable"),
            /*codex_linux_sandbox_exe*/ None,
        )
        .expect("runtime paths");

        let error = FileSystemSandboxRunner::new(paths)
            .sandbox_command(&sandbox)
            .expect_err("non-native policy cwd should be rejected");
        assert_eq!(
            error,
            crate::rpc::invalid_request(format!(
                "'{cwd}' is invalid on '{}'",
                std::env::consts::OS
            ))
        );
    }

    /// Removing the selected directory must not change permission anchoring or prevent launch.
    #[test]
    fn sandbox_exec_request_uses_filesystem_root_and_preserves_policy_cwd() {
        let codex_self_exe = std::env::current_exe().expect("current exe");
        let runtime_paths =
            ExecServerRuntimeOptions::new(codex_self_exe.clone(), Some(codex_self_exe))
                .expect("runtime paths");
        let runner = FileSystemSandboxRunner::new(runtime_paths);
        let selected = tempfile::tempdir().expect("selected directory");
        let selected_cwd = AbsolutePathBuf::from_absolute_path(selected.path()).expect("cwd");
        let root = selected_cwd.ancestors().last().expect("filesystem root");
        let policy = restricted_policy(vec![special_entry(
            FileSystemSpecialPath::Root,
            FileSystemAccessMode::Read,
        )]);
        let mut sandbox_context =
            sandbox_context_with_cwd(&policy, PathUri::from_abs_path(&selected_cwd));
        sandbox_context.sandbox_override = SandboxOverride::EscalatedSandboxWithRestrictions;
        selected.close().expect("remove selected directory");

        let request = runner
            .sandbox_command(&sandbox_context)
            .expect("sandbox command");

        assert_eq!(
            (
                request.cwd,
                request.sandbox_policy_cwd,
                request.sandbox_override
            ),
            (
                PathUri::from_abs_path(&root),
                PathUri::from_abs_path(&selected_cwd),
                SandboxOverride::EscalatedSandboxWithRestrictions,
            )
        );
    }

    #[cfg(unix)]
    #[test]
    fn helper_executable_reads_do_not_expand_workspace_or_network_access() {
        let temp = tempfile::tempdir().expect("temp dir");
        let cwd = AbsolutePathBuf::from_absolute_path(temp.path().canonicalize().expect("cwd"))
            .expect("absolute cwd");
        let helper = cwd.join("bin/codex");
        let linux_helper = cwd.join("aliases/codex-linux-sandbox");
        let paths =
            ExecServerRuntimeOptions::new(helper.to_path_buf(), Some(linux_helper.to_path_buf()))
                .expect("runtime paths");
        let policy = restricted_policy(vec![special_entry(
            FileSystemSpecialPath::project_roots(/*subpath*/ None),
            FileSystemAccessMode::Write,
        )]);
        let permissions =
            PermissionProfile::from_runtime_permissions(&policy, NetworkSandboxPolicy::Enabled);
        let mut sandbox = crate::FileSystemSandboxContext::from_permission_profile(
            permissions,
            PathUri::from_abs_path(&cwd),
        );
        let runner = FileSystemSandboxRunner::new(paths);
        let workspace = cwd.join("workspace");

        for roots in [vec![PathUri::from_abs_path(&workspace)], Vec::new()] {
            let expect_workspace_write = !roots.is_empty();
            sandbox.workspace_roots = roots;
            let command = runner.sandbox_command(&sandbox).expect("sandbox command");
            let (policy, network) = command.permission_profile.to_runtime_permissions();

            assert_eq!(network, NetworkSandboxPolicy::Restricted);
            assert!(policy.include_platform_defaults());
            assert_eq!(
                policy.can_write_local_path_with_cwd(&workspace, &cwd),
                expect_workspace_write
            );
            assert!(!policy.can_write_local_path_with_cwd(&cwd, &cwd));
            for executable in [&helper, &linux_helper] {
                let sibling = executable.parent().unwrap().join("credentials.json");
                assert!(policy.can_read_local_path_with_cwd(executable, &cwd));
                assert!(!policy.can_write_local_path_with_cwd(executable, &cwd));
                assert!(!policy.can_read_local_path_with_cwd(&sibling, &cwd));
            }
        }
    }

    fn restricted_policy(entries: Vec<FileSystemSandboxEntry>) -> FileSystemSandboxPolicy {
        FileSystemSandboxPolicy::restricted(entries)
    }

    fn sandbox_context_with_cwd(
        policy: &FileSystemSandboxPolicy,
        cwd: PathUri,
    ) -> crate::FileSystemSandboxContext {
        codex_file_system::FileSystemSandboxContext::from_permission_profile(
            PermissionProfile::from_runtime_permissions(policy, NetworkSandboxPolicy::Restricted),
            cwd,
        )
    }

    fn path_entry(path: AbsolutePathBuf, access: FileSystemAccessMode) -> FileSystemSandboxEntry {
        FileSystemSandboxEntry {
            path: path.into(),
            access,
            missing_path_behavior: None,
        }
    }

    fn special_entry(
        value: FileSystemSpecialPath,
        access: FileSystemAccessMode,
    ) -> FileSystemSandboxEntry {
        FileSystemSandboxEntry {
            path: FileSystemPath::Special { value },
            access,
            missing_path_behavior: None,
        }
    }
}
