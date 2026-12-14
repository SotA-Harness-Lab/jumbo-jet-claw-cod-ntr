// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: no Windows code

//! Configured Windows sandbox modes, which remote executors inherit.

use super::Config;
use super::apply_requirement_constrained_value;
use codex_config::ConstrainedWithSource;
use codex_config::types::WindowsSandboxModeToml;
use codex_protocol::config_types::WindowsSandboxLevel;
use codex_sandboxing::SandboxType;

impl Config {
    /// Configured backend. Remote executors inherit this.
    pub fn windows_sandbox_type_from_config(&self) -> SandboxType {
        self.permissions.windows_sandbox_type
    }
}

#[derive(Debug, PartialEq)]
pub struct PreparedWindowsSandboxConfig {
    /// Explicit or requirement-constrained mode; excludes feature-only fallback.
    pub mode: Option<WindowsSandboxModeToml>,
    /// Selected implementation, kept separate from the legacy setup level.
    pub sandbox_type: SandboxType,
    /// Effective sandbox level after Windows requirements have been applied.
    pub level: WindowsSandboxLevel,
}

/// Applies Windows requirements to the configured mode or feature-derived level.
/// The feature-derived level must already reflect managed feature requirements.
pub fn prepare_windows_sandbox_config(
    configured_mode: Option<WindowsSandboxModeToml>,
    feature_level: WindowsSandboxLevel,
    constraint: &mut ConstrainedWithSource<Option<WindowsSandboxModeToml>>,
    warnings: &mut Vec<String>,
) -> std::io::Result<PreparedWindowsSandboxConfig> {
    if configured_mode == Some(WindowsSandboxModeToml::Mxc) {
        constraint.can_set(&configured_mode)?;
    }
    let selected_mode = configured_mode.or(match feature_level {
        WindowsSandboxLevel::Elevated => Some(WindowsSandboxModeToml::Elevated),
        WindowsSandboxLevel::RestrictedToken => Some(WindowsSandboxModeToml::Unelevated),
        WindowsSandboxLevel::Disabled => None,
    });
    apply_requirement_constrained_value("windows.sandbox", selected_mode, constraint, warnings)?;
    let effective_mode = *constraint.get();
    let mode = if constraint.source.is_some() {
        effective_mode
    } else {
        configured_mode
    };
    let (sandbox_type, level) = match effective_mode {
        Some(WindowsSandboxModeToml::Elevated) => (
            SandboxType::WindowsRestrictedToken,
            WindowsSandboxLevel::Elevated,
        ),
        Some(WindowsSandboxModeToml::Unelevated) => (
            SandboxType::WindowsRestrictedToken,
            WindowsSandboxLevel::RestrictedToken,
        ),
        Some(WindowsSandboxModeToml::Mxc) => {
            (SandboxType::WindowsMxc, WindowsSandboxLevel::Disabled)
        }
        None => (SandboxType::None, WindowsSandboxLevel::Disabled),
    };
    Ok(PreparedWindowsSandboxConfig {
        mode,
        sandbox_type,
        level,
    })
}

#[cfg(test)]
#[path = "windows_sandbox_config_tests.rs"]
mod tests;
