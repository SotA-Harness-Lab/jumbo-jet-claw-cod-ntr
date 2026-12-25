// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: keep a command running past its timeout and its long output on disk,
// record where a Claude Bash command ends up, run a Claude Bash command under zsh without `=` expansion,
// take a request to leave the sandbox in Full Access, have listed commands leave it from the start, and
// check a command a Claude Code allow rule covers without the user's forbidden and prompt command rules;
// no local Windows sandbox

//! Resolves exec arguments against the selected environment and effective turn permissions.
//! The live handler emits its skill event between parsing and preparation.

use super::ExecCommandArgs;
use super::ExecCommandWorkdirArgs;
use super::ResolvedCommand;
use super::get_command;
use crate::exec::DEFAULT_EXEC_COMMAND_TIMEOUT_MS;
use crate::exec_policy::ExecApprovalRequest;
use crate::exec_policy::prompt_is_rejected_by_policy;
use crate::function_tool::FunctionCallError;
use crate::guardian::routes_approval_policy_to_guardian;
use crate::sandboxing::SandboxPermissions;
use crate::session::session::Session;
use crate::session::step_context::StepContext;
use crate::session::turn_context::TurnEnvironment;
use crate::tools::handlers::EffectiveAdditionalPermissions;
use crate::tools::handlers::apply_granted_turn_permissions;
use crate::tools::handlers::file_system_sandbox_policy_context_for_cwd;
use crate::tools::handlers::implicit_granted_permissions;
use crate::tools::handlers::normalize_and_validate_additional_permissions;
use crate::tools::handlers::parse_arguments;
use crate::tools::handlers::parse_arguments_with_base_path;
use crate::tools::handlers::resolve_sandbox_permissions;
use crate::tools::sandboxing::ApprovalAction;
use crate::tools::sandboxing::ExecApprovalRequirement;
use crate::tools::sandboxing::default_exec_approval_requirement;
use crate::tools::sandboxing::ensure_executor_can_escalate_with_denied_reads;
use crate::windows_sandbox::windows_sandbox_level_for_legacy_checks;
use codex_features::Feature;
use codex_sandboxing::SandboxManager;
use codex_sandboxing::SandboxType;
use codex_sandboxing::SandboxablePreference;
use codex_shell_command::is_dangerous_command::DangerousCommandPlatform;
use codex_shell_command::shell_detect::detect_shell_type;
use codex_utils_absolute_path::AbsolutePathBuf;
use codex_utils_path_uri::PathConvention;
use codex_utils_path_uri::PathUri;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy)]
pub(crate) enum ExecCommandLifetime {
    Interactive,
    OneShot,
}

/// Command details available before the live handler reserves a process.
#[derive(Debug)]
pub(crate) struct PreparedExecCommand {
    pub(crate) turn_environment: TurnEnvironment,
    pub(crate) resolved: ResolvedCommand,
    pub(crate) hook_command: String,
    pub(crate) cwd: PathUri,
    pub(crate) permissions: EffectiveAdditionalPermissions,
    pub(crate) justification: Option<String>,
    pub(crate) prefix_rule: Option<Vec<String>>,
    pub(crate) tty: bool,
    pub(crate) yield_time_ms: u64,
    pub(crate) max_output_tokens: Option<usize>,
    pub(crate) completion_timeout: Option<Duration>,
    /// How long the starting call waits before it leaves the command in the background, where
    /// the caller set it in place of `yield_time_ms`.
    pub(crate) foreground_wait: Option<Duration>,
    /// File the command's working directory is written to after it succeeds, for a Claude
    /// `Bash` call whose `cd` carries over to the next command.
    pub(crate) cwd_report: Option<AbsolutePathBuf>,
    /// Whether the command is a Claude `Bash` call's, which zsh runs with `EQUALS` off.
    pub(crate) zsh_prelude: bool,
}

impl PreparedExecCommand {
    pub(crate) async fn approval_requirement(
        &self,
        session: &Session,
        step: &StepContext,
        call_id: &str,
    ) -> ExecApprovalRequirement {
        let environment = &self.turn_environment;
        let session_shell = session.user_shell();
        let configured_shell = environment.shell.as_ref().unwrap_or(session_shell.as_ref());
        // Legacy executors omit the platform. Unknown reported platforms use the
        // more conservative Windows rules rather than silently weakening checks.
        let command_platform = match environment.executor_platform_os.as_deref() {
            Some("linux" | "macos") => DangerousCommandPlatform::Posix,
            Some("windows") | Some(_) => DangerousCommandPlatform::Windows,
            None => DangerousCommandPlatform::host(),
        };
        let approval_policy = step.settings.approval_policy();
        let profile = environment.permission_profile();
        let sandbox_permissions = self.permissions.sandbox_permissions;
        // A Claude Code `allow` rule that covers the call outranks the user's own `forbidden`
        // and `prompt` command rules.
        let claude_allowed = crate::tools::claude::allow_rule_covers(session, call_id)
            .then(|| session.services.exec_policy.for_claude_allowed_command());
        let exec_policy = claude_allowed
            .as_ref()
            .unwrap_or(session.services.exec_policy.as_ref());
        let requirement = exec_policy
            .create_exec_approval_requirement_for_shell(
                ExecApprovalRequest {
                    command: &self.resolved.command,
                    approval_policy,
                    permission_profile: profile.clone(),
                    environment_policy: environment.config().exec_policy.as_ref(),
                    windows_sandbox_level: windows_sandbox_level_for_legacy_checks(
                        environment.config().windows_sandbox_type,
                        environment.config().windows_sandbox_level,
                    ),
                    sandbox_permissions: if self.permissions.permissions_preapproved {
                        SandboxPermissions::UseDefault
                    } else {
                        sandbox_permissions
                    },
                    prefix_rule: self.prefix_rule.clone(),
                    allow_prefix_rules: step.turn.allow_prefix_rules(),
                },
                configured_shell,
                command_platform,
            )
            .await;

        // With denied reads, a saved allow rule skips review but cannot grant broader writes.
        if let ExecApprovalRequirement::Skip {
            bypass_sandbox: true,
            ..
        } = requirement
            && sandbox_permissions.requires_escalated_permissions()
            && routes_approval_policy_to_guardian(
                approval_policy,
                step.settings.approvals_reviewer(),
            )
            && environment.has_denied_reads()
            && ensure_executor_can_escalate_with_denied_reads(environment.environment())
                .await
                .is_ok()
        {
            return default_exec_approval_requirement(
                approval_policy,
                &profile.file_system_sandbox_policy(),
            );
        }
        requirement
    }

    pub(crate) fn approval_action(
        &self,
        call_id: &str,
        requirement: &ExecApprovalRequirement,
    ) -> ApprovalAction {
        ApprovalAction::ExecCommand {
            id: call_id.to_owned(),
            environment_id: self.turn_environment.selection.environment_id.clone(),
            command: self.resolved.command.clone(),
            hook_command: self.hook_command.clone(),
            cwd: self.cwd.clone(),
            sandbox_permissions: self.permissions.sandbox_permissions,
            additional_permissions: self.permissions.additional_permissions.clone(),
            justification: self.justification.clone(),
            tty: self.tty,
            proposed_execpolicy_amendment: requirement.proposed_execpolicy_amendment().cloned(),
        }
    }
}

pub(crate) struct ParsedExecCommand<'a> {
    session: &'a Session,
    step: &'a StepContext,
    environment: &'a TurnEnvironment,
    pub(super) args: ExecCommandArgs,
    pub(super) cwd: PathUri,
    pub(super) native_cwd: Option<AbsolutePathBuf>,
    sandbox_permissions: SandboxPermissions,
}

/// A command the sandbox cannot run at all (`sudo`; `[harness] unsandboxed_commands`) asks to
/// leave it from the start, where the session can ask: the approval that takes is the
/// reviewer's or the user's. A script too involved to split into plain commands is left as
/// it is, and so is a session that cannot ask, which would only refuse the request.
fn leave_sandbox_for_listed_command(
    step: &StepContext,
    script: &str,
    sandbox_permissions: SandboxPermissions,
) -> SandboxPermissions {
    if sandbox_permissions.requests_sandbox_override()
        || prompt_is_rejected_by_policy(
            step.settings.approval_policy(),
            /*prompt_is_rule*/ false,
        )
        .is_some()
    {
        return sandbox_permissions;
    }
    let listed = step.turn.config.mod_config.harness.unsandboxed_commands();
    if listed.is_empty() {
        return sandbox_permissions;
    }
    if script_runs_listed_command(script, &listed) {
        SandboxPermissions::RequireEscalated
    } else {
        sandbox_permissions
    }
}

/// Whether one of the plain commands `script` consists of runs a program in `listed`, by the
/// program's name without its directory.
fn script_runs_listed_command(script: &str, listed: &[String]) -> bool {
    let Some(commands) = codex_shell_command::bash::parse_shell_script_into_commands(script) else {
        return false;
    };
    commands.iter().any(|command| {
        command
            .first()
            .and_then(|program| Path::new(program).file_name())
            .and_then(|name| name.to_str())
            .is_some_and(|name| listed.iter().any(|listed| listed == name))
    })
}

impl<'a> ParsedExecCommand<'a> {
    /// Resolve this call's workdir and arguments using the executor selected by the caller.
    pub(crate) fn parse(
        arguments: &str,
        session: &'a Session,
        step: &'a StepContext,
        turn_environment: &'a TurnEnvironment,
    ) -> Result<Self, FunctionCallError> {
        let workdir: ExecCommandWorkdirArgs = parse_arguments(arguments)?;
        let cwd = workdir.resolve_cwd(turn_environment)?;
        let environment = turn_environment.environment();

        // Remote executors enforce URI-native sandbox policy themselves. Only a host-local
        // sandbox needs a native cwd for resolving paths nested in the permissions config.
        let requires_host_native_cwd = !environment.is_remote()
            && SandboxManager::new().select_initial(
                turn_environment.permission_profile(),
                SandboxablePreference::Auto,
                step.turn
                    .network_for(turn_environment.permission_profile())
                    .is_some(),
            ) != SandboxType::None;
        // `to_abs_path()` alone cannot identify foreign drive paths: `file:///C:/repo` is
        // representable as `/C:/repo` on POSIX. Require the inferred convention to match too.
        let cwd_uses_native_convention =
            cwd.infer_path_convention() == Some(PathConvention::native());
        let native_cwd = match cwd.to_abs_path() {
            Ok(cwd) if cwd_uses_native_convention => Some(cwd),
            _ if !requires_host_native_cwd => None,
            Err(err) => return Err(FunctionCallError::RespondToModel(err.to_string())),
            Ok(_) => {
                return Err(FunctionCallError::RespondToModel(format!(
                    "path URI `{cwd}` does not use the host's native {} path convention",
                    PathConvention::native()
                )));
            }
        };
        let args: ExecCommandArgs = match native_cwd.as_ref() {
            Some(native_cwd) => {
                // The base path only resolves paths nested in the permissions config types.
                parse_arguments_with_base_path(arguments, native_cwd)?
            }
            None => {
                // Foreign executor cwd values cannot seed this host's AbsolutePathBufGuard.
                // Sandbox intent and URI-native roots are still sent to the executor.
                parse_arguments(arguments)?
            }
        };
        if args.tty && !session.features().enabled(Feature::UnifiedExecTty) {
            return Err(FunctionCallError::RespondToModel(
                "TTY execution is disabled by config; omit `tty` or set it to false.".to_string(),
            ));
        }
        let sandbox_permissions =
            resolve_sandbox_permissions(args.sandbox_permissions, args.justification.as_deref())?;
        let sandbox_permissions =
            leave_sandbox_for_listed_command(step, &args.cmd, sandbox_permissions);
        Ok(Self {
            session,
            step,
            environment: turn_environment,
            args,
            cwd,
            native_cwd,
            sandbox_permissions,
        })
    }

    pub(crate) fn prepare(
        self,
        lifetime: ExecCommandLifetime,
    ) -> Result<PreparedExecCommand, FunctionCallError> {
        let Self {
            session,
            step,
            environment: turn_environment,
            mut args,
            cwd,
            sandbox_permissions,
            ..
        } = self;
        // Remote environments may use a different OS and must build commands with their native
        // shell; fall back to the session shell when the environment did not report one.
        let shell = turn_environment
            .shell
            .clone()
            .map(Arc::new)
            .unwrap_or_else(|| session.user_shell());
        // TODO(anp): Resolve requested shells in remote environments instead of restricting
        // commands to the reported default shell.
        if turn_environment.environment().is_remote()
            && let Some(requested_shell) = args.shell.take()
        {
            let Some(remote_shell) = turn_environment.shell.as_ref() else {
                return Err(FunctionCallError::RespondToModel(format!(
                    "environment `{}` does not report a shell",
                    turn_environment.selection.environment_id
                )));
            };
            if detect_shell_type(Path::new(&requested_shell)) != Some(remote_shell.shell_type) {
                return Err(FunctionCallError::RespondToModel(format!(
                    "environment `{}` only supports `{}`",
                    turn_environment.selection.environment_id,
                    remote_shell.name()
                )));
            }
        }
        let resolved_command =
            get_command(&args, shell, turn_environment.config().allow_login_shell)
                .map_err(FunctionCallError::RespondToModel)?;
        let completion_timeout = match lifetime {
            ExecCommandLifetime::Interactive => None,
            ExecCommandLifetime::OneShot => {
                args.tty = false;
                Some(Duration::from_millis(
                    args.timeout_ms.unwrap_or(DEFAULT_EXEC_COMMAND_TIMEOUT_MS),
                ))
            }
        };

        let exec_permission_approvals_enabled =
            session.features().enabled(Feature::ExecPermissionApprovals);
        let requested_additional_permissions = args.additional_permissions.take();
        let sandbox_context =
            turn_environment.sandbox_context(/*additional_permissions*/ None);
        let permission_context = file_system_sandbox_policy_context_for_cwd(&sandbox_context, &cwd);
        let mut permissions = apply_granted_turn_permissions(
            step,
            turn_environment,
            &cwd,
            sandbox_permissions,
            requested_additional_permissions.clone(),
        );
        let additional_permissions_allowed = exec_permission_approvals_enabled
            || (session.features().enabled(Feature::RequestPermissionsTool)
                && permissions.permissions_preapproved);

        // Sticky turn permissions have already been approved, so they should
        // continue through the normal exec approval flow for the command.
        let approval_policy = step.settings.approval_policy();
        if permissions.sandbox_permissions.requests_sandbox_override()
            && !permissions.permissions_preapproved
            // Full Access has no sandbox to leave.
            && !crate::exec_policy::has_full_access(
                approval_policy,
                turn_environment.permission_profile(),
            )
            && prompt_is_rejected_by_policy(approval_policy, /*prompt_is_rule*/ false).is_some()
        {
            return Err(FunctionCallError::RespondToModel(format!(
                "approval policy is {approval_policy:?}; reject command — you cannot ask for escalated permissions if the approval policy is {approval_policy:?}"
            )));
        }

        permissions.additional_permissions = implicit_granted_permissions(
            sandbox_permissions,
            requested_additional_permissions.as_ref(),
            &permissions,
        )
        .map_or_else(
            || {
                normalize_and_validate_additional_permissions(
                    additional_permissions_allowed,
                    approval_policy,
                    permissions.sandbox_permissions,
                    permissions.additional_permissions,
                    permissions.permissions_preapproved,
                    &permission_context,
                )
            },
            |permissions| Ok(Some(permissions)),
        )
        .map_err(FunctionCallError::RespondToModel)?;

        Ok(PreparedExecCommand {
            turn_environment: turn_environment.clone(),
            resolved: resolved_command,
            hook_command: args.cmd,
            yield_time_ms: args.yield_time_ms,
            max_output_tokens: args.max_output_tokens,
            completion_timeout,
            foreground_wait: match lifetime {
                ExecCommandLifetime::Interactive => {
                    args.foreground_wait_ms.map(Duration::from_millis)
                }
                ExecCommandLifetime::OneShot => None,
            },
            cwd,
            tty: args.tty,
            permissions,
            justification: args.justification,
            prefix_rule: args.prefix_rule,
            cwd_report: None,
            zsh_prelude: false,
        })
    }
}

#[cfg(test)]
mod listed_command_tests {
    use super::script_runs_listed_command;

    #[test]
    fn a_listed_command_is_found_by_its_name_anywhere_in_a_plain_script() {
        let listed = vec!["sudo".to_string()];
        assert!(script_runs_listed_command("sudo apt-get update", &listed));
        assert!(script_runs_listed_command("/usr/bin/sudo -n true", &listed));
        assert!(script_runs_listed_command(
            "cd /tmp && sudo make install",
            &listed
        ));
        assert!(!script_runs_listed_command("echo sudo", &listed));
        assert!(!script_runs_listed_command("sudoedit /etc/hosts", &listed));
        assert!(!script_runs_listed_command("sudo true", &[]));
    }
}
