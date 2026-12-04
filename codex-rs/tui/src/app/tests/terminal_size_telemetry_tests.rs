// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: observations follow the configured OTLP metrics exporter alone

//! Terminal-size observation eligibility follows the config reloaded for resume.

use super::*;
use pretty_assertions::assert_eq;

#[tokio::test]
async fn terminal_size_telemetry_follows_the_reloaded_otlp_exporter() -> Result<()> {
    let (mut app, _app_event_rx, _op_rx) = Box::pin(make_test_app_with_channels()).await;
    let cwd = app.config.cwd.to_path_buf();
    let mut enabled = Vec::new();
    for config in [
        "",
        "[otel]\nmetrics_exporter = \"none\"\n",
        "[otel.metrics_exporter.otlp-http]\nendpoint = \"http://127.0.0.1:4318/v1/metrics\"\nprotocol = \"json\"\n",
        "[otel.metrics_exporter.otlp-grpc]\nendpoint = \"http://127.0.0.1:4317\"\n",
    ] {
        std::fs::write(app.config.codex_home.join("config.toml"), config)?;
        let (config, local_settings) = Box::pin(app.rebuild_config_for_resume_or_fallback(
            &cwd,
            cwd.clone(),
            (&app.config, &app.local_settings),
            &app.app_server_target,
        ))
        .await?;
        app.config = config;
        app.local_settings = local_settings;
        enabled.push(crate::terminal_size_telemetry::enabled(&app.config));
    }
    assert_eq!(enabled, vec![false, false, true, true]);
    Ok(())
}
