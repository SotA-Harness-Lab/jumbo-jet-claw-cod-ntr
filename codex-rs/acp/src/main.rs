// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

// The embedded app server's request future is deep; see `codex-exec`'s entry point.
#![recursion_limit = "256"]

//! Entry point of the `jjcn-acp` binary: the ACP agent alone, without the rest of `jjcn`.
//!
//! `jjcn acp` runs the same [`codex_acp::run_main`]. This binary exists so that the crate can be
//! built and tested on its own.
use clap::Parser;
use codex_acp::Cli;
use codex_acp::run_main;
use codex_arg0::Arg0DispatchPaths;
use codex_arg0::arg0_dispatch_or_else;
use codex_utils_cli::CliConfigOverrides;

#[derive(Parser, Debug)]
struct TopCli {
    #[clap(flatten)]
    config_overrides: CliConfigOverrides,

    #[clap(flatten)]
    inner: Cli,
}

fn main() -> anyhow::Result<()> {
    arg0_dispatch_or_else(|arg0_paths: Arg0DispatchPaths| async move {
        let top_cli = TopCli::parse();
        let mut inner = top_cli.inner;
        inner
            .config_overrides
            .prepend_root_overrides(top_cli.config_overrides);
        run_main(inner, arg0_paths).await
    })
}
