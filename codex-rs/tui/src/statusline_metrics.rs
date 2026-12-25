// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: counters go only to a collector the user configures

//! Aggregate statusline counters with fixed labels for the metrics collector configured at launch.

use crate::chatwidget::ChatWidget;
use codex_config::types::OtelConfig;
use codex_config::types::OtelExporterKind;
use codex_otel::MetricsClient;

#[derive(Default)]
pub(crate) struct StatuslineMetrics {
    first_prompt_recorded: bool,
    collector: Option<MetricsClient>,
}

impl StatuslineMetrics {
    pub(crate) fn new(
        otel: &OtelConfig,
        metrics: Option<MetricsClient>,
        _originator: &str,
    ) -> Self {
        // Only a collector the user configured receives these counters.
        let eligible = !matches!(otel.metrics_exporter, OtelExporterKind::None);
        Self {
            first_prompt_recorded: false,
            collector: metrics.filter(|_| eligible),
        }
    }

    pub(crate) fn begin_visit(&mut self) {
        self.first_prompt_recorded = false;
    }

    pub(crate) fn record_first_prompt(&mut self, chat: &ChatWidget) {
        if self.first_prompt_recorded {
            return;
        }
        self.first_prompt_recorded = true;
        let mode = if !chat.custom_statusline_enabled() {
            "feature_off"
        } else if chat.selected_statusline_provider().is_some() {
            "custom"
        } else {
            "builtin"
        };
        self.record("codex.statusline.first_prompt", &[("mode", mode)]);
    }

    pub(crate) fn record(&self, name: &'static str, labels: &[(&'static str, &'static str)]) {
        if let Some(client) = &self.collector {
            let _ = client.counter(name, /*inc*/ 1, labels);
        }
    }
}

#[cfg(test)]
#[path = "statusline_metrics_tests.rs"]
pub(crate) mod tests;
