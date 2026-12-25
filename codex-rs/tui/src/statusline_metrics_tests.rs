// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: counters go only to a collector the user configures

#![cfg(test)]
//! Collect the full label set so identifying attributes fail the same assertions as wrong counts.

use super::*;
use codex_otel::MetricsConfig;
use opentelemetry_sdk::metrics::InMemoryMetricExporter;
use opentelemetry_sdk::metrics::data::AggregatedMetrics;
use opentelemetry_sdk::metrics::data::MetricData;
use opentelemetry_sdk::metrics::data::ScopeMetrics;
use pretty_assertions::assert_eq;

pub(crate) struct Collector {
    client: MetricsClient,
}

impl Collector {
    pub(crate) fn new() -> Self {
        let config = MetricsConfig::in_memory(
            "test",
            "codex-tui",
            "test",
            InMemoryMetricExporter::default(),
        )
        .with_runtime_reader();
        Self {
            client: MetricsClient::new(config).unwrap(),
        }
    }

    pub(crate) fn metrics(&self) -> StatuslineMetrics {
        StatuslineMetrics {
            collector: Some(self.client.clone()),
            ..Default::default()
        }
    }

    pub(crate) fn snapshot(&self) -> Vec<String> {
        let batch = self.client.snapshot().unwrap();
        let mut result = Vec::new();
        for metric in batch.scope_metrics().flat_map(ScopeMetrics::metrics) {
            let Some(name) = metric.name().strip_prefix("codex.statusline.") else {
                continue;
            };
            let AggregatedMetrics::U64(MetricData::Sum(sum)) = metric.data() else {
                panic!("expected a counter for {name}");
            };
            for point in sum.data_points() {
                let labels: String = point
                    .attributes()
                    .map(|a| format!(" {}={}", a.key, a.value))
                    .collect();
                result.push(format!("{name}{labels} {}", point.value()));
            }
        }
        result.sort_unstable();
        result
    }
}

#[test]
fn metrics_use_the_collector_configured_at_launch() {
    let collector = Collector::new();
    let mut otel = OtelConfig::default();
    let metrics = StatuslineMetrics::new(&otel, Some(collector.client.clone()), "codex-tui");
    otel.metrics_exporter = OtelExporterKind::OtlpGrpc {
        endpoint: "http://localhost:4317".into(),
        headers: Default::default(),
        tls: None,
    };
    metrics.record("codex.statusline.picker_opened", &[]);
    assert!(collector.snapshot().is_empty());
    let restarted = StatuslineMetrics::new(&otel, Some(collector.client.clone()), "codex-tui");
    restarted.record("codex.statusline.picker_opened", &[]);
    assert_eq!(collector.snapshot(), ["picker_opened 1"]);
}
