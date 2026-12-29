// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! `jjcn acp`: jjcn as an agent of the Agent Client Protocol (ACP), version 1, over stdio.
//!
//! The process reads JSON-RPC requests from stdin and writes responses and notifications to
//! stdout, one JSON message per line. Nothing else is written to stdout; logs go to stderr.
//! Sessions run in an app server embedded in this process, the same one the terminal
//! interface and `jjcn exec` use, so hooks, skills, MCP servers and subagents behave as they
//! do there.

mod agent;
mod config_options;
mod diff;
mod jsonrpc;
mod mapping;
mod mcp;
mod permissions;
mod prompt;
mod questions;
mod tools;
mod transport;

use agent::Agent;
use agent::AgentOptions;
use anyhow::Context;
use clap::Parser;
use codex_app_server_client::DEFAULT_IN_PROCESS_CHANNEL_CAPACITY;
use codex_app_server_client::EnvironmentManager;
use codex_app_server_client::ExecServerRuntimeOptions;
use codex_app_server_client::InProcessAppServerClient;
use codex_app_server_client::InProcessClientStartArgs;
use codex_app_server_protocol::ConfigWarningNotification;
use codex_arg0::Arg0DispatchPaths;
use codex_cloud_config::managed_config_bundle_loader_for_storage;
use codex_config::CloudConfigBundleLoader;
use codex_config::ConfigLoadOptions;
use codex_config::LoaderOverrides;
use codex_core::check_execpolicy_for_warnings;
use codex_core::config::ConfigBuilder;
use codex_core::config::ConfigOverrides;
use codex_core::config::bootstrap_auth_config;
use codex_core::config::find_codex_home;
use codex_core::config::load_config_toml_with_layer_stack;
use codex_core::format_exec_policy_error_with_source;
use codex_feedback::CodexFeedback;
use codex_login::default_client::set_default_client_residency_requirement;
use codex_login::default_client::set_default_originator;
use codex_login::enforce_login_restrictions;
use codex_login::is_workload_identity_selected;
use codex_model_provider_info::OPENAI_PROVIDER_ID;
use codex_protocol::protocol::SessionSource;
use codex_utils_absolute_path::AbsolutePathBuf;
use codex_utils_cli::CliConfigOverrides;
use std::sync::Arc;
use tokio::io::BufReader;
use tokio::sync::mpsc;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::prelude::*;
use transport::Outbound;

/// Name this process gives the model provider and the app server.
const CLIENT_NAME: &str = "jjcn_acp";

/// Run jjcn as an Agent Client Protocol agent on stdin and stdout.
#[derive(Parser, Debug)]
#[command(version)]
pub struct Cli {
    /// Fail on settings the configuration does not know instead of ignoring them.
    #[arg(long = "strict-config", global = true, default_value_t = false)]
    pub strict_config: bool,

    #[clap(skip)]
    pub config_overrides: CliConfigOverrides,
}

/// Serves ACP on stdin and stdout until the client closes stdin.
pub async fn run_main(cli: Cli, arg0_paths: Arg0DispatchPaths) -> anyhow::Result<()> {
    // Stdout belongs to the protocol: every log line goes to stderr.
    let stderr_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("error"));
    let _ = tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(std::io::stderr)
                .with_filter(stderr_filter),
        )
        .try_init();

    if let Err(err) = set_default_originator(CLIENT_NAME.to_string()) {
        tracing::warn!(?err, "failed to set the originator");
    }

    let Cli {
        strict_config,
        config_overrides,
    } = cli;
    let cli_kv_overrides = config_overrides
        .parse_overrides()
        .map_err(|err| anyhow::anyhow!("error parsing `-c` overrides: {err}"))?;
    let config_cwd = AbsolutePathBuf::current_dir()?;
    let codex_home = find_codex_home().context("error finding the jjcn home directory")?;
    let loader_overrides = LoaderOverrides::default();

    let embedded_network_policy =
        codex_app_server_client::EmbeddedNetworkPolicy::load(&loader_overrides).await;
    let bootstrap_config = load_config_toml_with_layer_stack(
        &codex_home,
        Some(&config_cwd),
        cli_kv_overrides.clone(),
        ConfigLoadOptions {
            loader_overrides: loader_overrides.clone(),
            strict_config,
            cloud_config_bundle: CloudConfigBundleLoader::default(),
        },
    )
    .await
    .context("error loading config.toml")?;
    let bootstrap_auth = embedded_network_policy
        .bind_bootstrap_auth(bootstrap_auth_config(&codex_home, &bootstrap_config)?);
    let cloud_config_bundle = managed_config_bundle_loader_for_storage(
        bootstrap_auth,
        bootstrap_config.config_layer_stack.requirements_toml(),
        /*enable_codex_api_key_env*/ false,
        /*resolution*/ None,
    )
    .await?;

    let overrides = ConfigOverrides {
        codex_self_exe: arg0_paths.codex_self_exe.clone(),
        codex_linux_sandbox_exe: arg0_paths.codex_linux_sandbox_exe.clone(),
        ..Default::default()
    };
    let mut config = ConfigBuilder::default()
        .codex_home(codex_home.to_path_buf())
        .cli_overrides(cli_kv_overrides.clone())
        .harness_overrides(overrides)
        .loader_overrides(loader_overrides.clone())
        .strict_config(strict_config)
        .cloud_config_bundle(cloud_config_bundle.clone())
        .build()
        .await?;
    embedded_network_policy.activate(&mut config);

    match check_execpolicy_for_warnings(&config.config_layer_stack).await {
        Ok(None) => {}
        Ok(Some(err)) | Err(err) => {
            anyhow::bail!(
                "error loading rules:\n{}",
                format_exec_policy_error_with_source(&err)
            );
        }
    }
    set_default_client_residency_requirement(config.enforce_residency.value());
    if !is_workload_identity_selected()
        && let Err(err) = enforce_login_restrictions(&config.auth_config()).await
    {
        anyhow::bail!("{err}");
    }

    // A missing sign-in is reported to the client only where signing in is what the model
    // provider needs: an overridden endpoint may bring its own credentials.
    let openai_auth = config.model_provider_id == OPENAI_PROVIDER_ID
        && config.model_provider.base_url.is_none()
        && !is_workload_identity_selected();

    let config_warnings: Vec<ConfigWarningNotification> = config
        .startup_warnings
        .iter()
        .map(|warning| ConfigWarningNotification {
            summary: warning.clone(),
            details: None,
            path: None,
            range: None,
        })
        .collect();
    let local_runtime_paths = ExecServerRuntimeOptions::from_optional_paths(
        arg0_paths.codex_self_exe.clone(),
        arg0_paths.codex_linux_sandbox_exe.clone(),
    )?;
    #[cfg(target_os = "macos")]
    let local_runtime_paths = local_runtime_paths.with_allowed_symlinked_codex_home(
        codex_config::allowed_symlinked_codex_home(&config.config_layer_stack, &config.codex_home),
    );
    let state_db = codex_core::init_state_db(&config).await;
    let environment_manager = EnvironmentManager::from_codex_home(
        config.codex_home.clone(),
        Some(local_runtime_paths),
        embedded_network_policy.bind(config.http_client_factory()),
    )
    .await?;

    let client = InProcessAppServerClient::start(InProcessClientStartArgs {
        // Approvals are answered by the user through the client, so a rule or a hook that
        // wants a person asked gets one.
        required_human_approval: true,
        arg0_paths,
        config: Arc::new(config.clone()),
        cli_overrides: cli_kv_overrides,
        // Each session names its own working directory; this is the default for the rest.
        loader_overrides: LoaderOverrides {
            default_cwd: Some(config.cwd.clone()),
            ..loader_overrides
        },
        strict_config,
        cloud_config_bundle,
        embedded_network_policy,
        feedback: CodexFeedback::new(),
        log_db: None,
        state_db,
        environment_manager: Arc::new(environment_manager),
        config_warnings,
        session_source: SessionSource::Cli,
        enable_codex_api_key_env: true,
        client_name: CLIENT_NAME.to_string(),
        client_version: env!("CARGO_PKG_VERSION").to_string(),
        experimental_api: true,
        mcp_server_openai_form_elicitation: false,
        opt_out_notification_methods: Vec::new(),
        channel_capacity: DEFAULT_IN_PROCESS_CHANNEL_CAPACITY,
    })
    .await
    .map_err(|err| anyhow::anyhow!("failed to start the embedded app server: {err}"))?;

    let (outbound, lines) = Outbound::channel();
    let (incoming_tx, incoming_rx) = mpsc::unbounded_channel();
    let writer = tokio::spawn(transport::write_lines(lines, tokio::io::stdout()));
    let reader = tokio::spawn(transport::read_lines(
        BufReader::new(tokio::io::stdin()),
        incoming_tx,
        outbound.clone(),
    ));

    let options = AgentOptions {
        openai_auth,
        initial_mode: std::env::var(config_options::INITIAL_MODE_ENV)
            .ok()
            .filter(|mode| !mode.is_empty()),
    };
    // Returns when stdin closes. Dropping the agent drops the last sender of the outbound
    // queue, which lets the writer drain what is queued and end.
    Agent::new(client, outbound, options).run(incoming_rx).await;
    reader.abort();
    match writer.await {
        Ok(result) => result.context("failed to write to stdout")?,
        Err(err) => tracing::warn!("the stdout writer ended abnormally: {err}"),
    }
    Ok(())
}
