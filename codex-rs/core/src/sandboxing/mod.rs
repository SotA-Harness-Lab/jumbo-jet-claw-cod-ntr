// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: a local launch takes no Windows sandbox arguments

/*
Module: sandboxing

Core keeps the prepared sandbox request with its execution options until the
local launcher takes ownership. Remote launches retain the portable paths and
permissions sent to the executor.
*/

use crate::exec::ExecCapturePolicy;
use crate::exec::ExecExpiration;
use crate::exec::StdoutStream;
use crate::exec::capture_sandbox_request;
#[cfg(target_os = "macos")]
use crate::spawn::CODEX_SANDBOX_ENV_VAR;
use crate::spawn::CODEX_SANDBOX_NETWORK_DISABLED_ENV_VAR;
use codex_file_system::FileSystemSandboxContext;
use codex_network_proxy::ManagedNetworkSandboxContext;
use codex_network_proxy::RemoteNetworkProxyLaunchConfig;
use codex_protocol::error::CodexErr;
use codex_protocol::exec_output::ExecToolCallOutput;
use codex_protocol::models::PermissionProfile;
pub use codex_protocol::models::SandboxPermissions;
use codex_protocol::sandbox::SandboxOverride;
use codex_sandboxing::SandboxExecRequest;
use codex_sandboxing::SandboxManager;
use codex_sandboxing::SandboxTransformRequest;
use codex_sandboxing::SandboxType;
use codex_sandboxing::WrappedSandboxCommand;
use codex_utils_absolute_path::AbsolutePathBuf;
use codex_utils_path_uri::PathUri;
use std::collections::HashMap;
use std::ffi::OsStr;

#[derive(Debug)]
pub(crate) struct ExecOptions {
    pub(crate) expiration: ExecExpiration,
    pub(crate) capture_policy: ExecCapturePolicy,
}

#[derive(Clone, Debug)]
pub(crate) struct ExecServerEnvConfig {
    pub(crate) policy: codex_exec_server::ExecEnvPolicy,
    pub(crate) local_policy_env: HashMap<String, String>,
}

#[derive(Debug)]
pub struct ExecRequest {
    // Only the capture adapter takes ownership. Other launchers borrow the prepared workload.
    launch: SandboxExecRequest,
    pub(crate) exec_server_env_config: Option<ExecServerEnvConfig>,
    pub(crate) exec_server_shell_snapshot: Option<codex_exec_server::ShellSnapshotRequest>,
    pub expiration: ExecExpiration,
    pub capture_policy: ExecCapturePolicy,
    pub(crate) exec_server_sandbox: Option<FileSystemSandboxContext>,
    pub(crate) exec_server_enforce_managed_network: bool,
    pub(crate) exec_server_managed_network: Option<ManagedNetworkSandboxContext>,
    pub(crate) exec_server_network_proxy: Option<RemoteNetworkProxyLaunchConfig>,
}

/// A prepared workload whose sandbox can be entered by spawning its command.
pub struct DirectSandboxCommand<'a> {
    pub program: &'a OsStr,
    pub args: &'a [String],
    pub cwd: &'a PathUri,
    pub env: &'a HashMap<String, String>,
    pub arg0: &'a Option<String>,
    pub attachments: &'a [i32],
}

/// A local launch whose command has already been prepared for its selected sandbox.
#[derive(Debug)]
pub struct PreparedLocalExecRequest(ExecRequest);

impl PreparedLocalExecRequest {
    /// Attach capture options to a prepared command.
    pub async fn from_wrapped(
        command: WrappedSandboxCommand,
        expiration: ExecExpiration,
        capture_policy: ExecCapturePolicy,
    ) -> Result<Self, CodexErr> {
        let request = ExecRequest::from_sandbox_exec_request(
            command.into_command_request()?,
            ExecOptions {
                expiration,
                capture_policy,
            },
        )
        .await?;
        Ok(Self(request))
    }

    /// Borrow the prepared command for a caller that owns its terminal and output streams.
    pub fn direct_command(&self) -> Option<DirectSandboxCommand<'_>> {
        let launch = &self.0.launch;
        let (program, args) = launch.program_and_args()?;
        Some(DirectSandboxCommand {
            program,
            args,
            arg0: &launch.arg0,
            attachments: launch.attached_fds.as_slice(),
            cwd: &launch.cwd,
            env: &launch.env,
        })
    }

    pub fn into_exec_request(self) -> ExecRequest {
        self.0
    }
}

impl AsRef<ExecRequest> for PreparedLocalExecRequest {
    fn as_ref(&self) -> &ExecRequest {
        &self.0
    }
}

impl ExecRequest {
    /// Borrow the host executable and arguments for a local launch.
    pub(crate) fn program_and_args(&self) -> Option<(&OsStr, &[String])> {
        self.launch.program_and_args()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        command: Vec<String>,
        cwd: AbsolutePathBuf,
        env: HashMap<String, String>,
        expiration: ExecExpiration,
        capture_policy: ExecCapturePolicy,
        sandbox: SandboxType,
        permission_profile: PermissionProfile,
        arg0: Option<String>,
    ) -> Self {
        let cwd = PathUri::from_abs_path(&cwd);
        let sandbox_policy_cwd = cwd.clone();
        Self {
            launch: SandboxExecRequest {
                native_program: None,
                attached_fds: Vec::new(),
                command,
                cwd,
                env,
                network: None,
                network_environment_id: None,
                sandbox,
                sandbox_policy_cwd,
                permission_profile,
                arg0,
                sandbox_override: SandboxOverride::NoOverride,
            },
            expiration,
            capture_policy,
            exec_server_env_config: None,
            exec_server_shell_snapshot: None,
            exec_server_sandbox: None,
            exec_server_enforce_managed_network: false,
            exec_server_managed_network: None,
            exec_server_network_proxy: None,
        }
    }

    pub fn sandbox(&self) -> SandboxType {
        self.launch.sandbox
    }

    pub(crate) fn argv(&self) -> &[String] {
        &self.launch.command
    }

    pub(crate) fn cwd(&self) -> &PathUri {
        &self.launch.cwd
    }

    pub(crate) fn env(&self) -> &HashMap<String, String> {
        &self.launch.env
    }

    pub(crate) fn attachments(&self) -> &[i32] {
        self.launch.attached_fds.as_slice()
    }

    pub(crate) fn arg0(&self) -> &Option<String> {
        &self.launch.arg0
    }

    pub(crate) fn sandbox_policy_cwd(&self) -> &PathUri {
        &self.launch.sandbox_policy_cwd
    }

    /// Prepare an authorized local attempt for a launcher that owns its pipes or terminal.
    pub(crate) async fn prepare_local_sandbox(
        manager: &SandboxManager,
        request: SandboxTransformRequest<'_>,
        options: ExecOptions,
        sandbox_override: SandboxOverride,
    ) -> Result<Self, CodexErr> {
        let mut request = manager.transform(request)?.into_command_request()?;
        request.sandbox_override = sandbox_override;
        Self::from_sandbox_exec_request(request, options).await
    }

    pub(crate) async fn from_sandbox_exec_request(
        mut request: SandboxExecRequest,
        options: ExecOptions,
    ) -> Result<Self, CodexErr> {
        codex_exec_server::run_integrity_checks((&request).into()).await;
        #[cfg(target_os = "macos")]
        let sandbox = request.sandbox;
        let permission_profile = &request.permission_profile;
        let env = &mut request.env;
        let ExecOptions {
            expiration,
            capture_policy,
        } = options;
        let network_sandbox_policy = permission_profile.network_sandbox_policy();
        if !network_sandbox_policy.is_enabled() {
            env.insert(
                CODEX_SANDBOX_NETWORK_DISABLED_ENV_VAR.to_string(),
                "1".to_string(),
            );
        }
        #[cfg(target_os = "macos")]
        if sandbox == SandboxType::MacosSeatbelt {
            env.insert(CODEX_SANDBOX_ENV_VAR.to_string(), "seatbelt".to_string());
        }
        Ok(Self {
            launch: request,
            expiration,
            capture_policy,
            exec_server_env_config: None,
            exec_server_shell_snapshot: None,
            exec_server_sandbox: None,
            exec_server_enforce_managed_network: false,
            exec_server_managed_network: None,
            exec_server_network_proxy: None,
        })
    }
}

pub async fn execute_env(
    exec_request: ExecRequest,
    stdout_stream: Option<StdoutStream>,
) -> codex_protocol::error::Result<ExecToolCallOutput> {
    execute_exec_request_with_after_spawn(exec_request, stdout_stream, /*after_spawn*/ None).await
}

pub async fn execute_exec_request_with_after_spawn(
    exec_request: ExecRequest,
    stdout_stream: Option<StdoutStream>,
    after_spawn: Option<Box<dyn FnOnce() + Send>>,
) -> codex_protocol::error::Result<ExecToolCallOutput> {
    capture_sandbox_request(
        exec_request.launch,
        ExecOptions {
            expiration: exec_request.expiration,
            capture_policy: exec_request.capture_policy,
        },
        stdout_stream,
        after_spawn,
    )
    .await
}
