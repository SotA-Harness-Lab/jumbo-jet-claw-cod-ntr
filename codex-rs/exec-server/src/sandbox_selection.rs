// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: no local Windows sandbox

//! Translates Windows sandbox selection and validates explicit remote MXC requests.

use codex_file_system::FileSystemSandboxContext;
use codex_file_system::WindowsSandboxSelection;
use codex_sandboxing::SandboxSelection;
use codex_sandboxing::SandboxType;
use codex_sandboxing::SandboxablePreference;

pub(crate) fn validate_remote_mxc(info: &crate::EnvironmentInfo) -> std::io::Result<()> {
    if !info.capabilities.windows_mxc {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "exec-server does not support the requested MXC Windows sandbox; update the executor",
        ));
    }
    Ok(())
}

pub(crate) fn sandbox_selection(context: &FileSystemSandboxContext) -> SandboxSelection {
    if context.windows_sandbox_selection == WindowsSandboxSelection::Mxc {
        return SandboxSelection::Explicit(SandboxType::WindowsMxc);
    }
    SandboxSelection::Platform {
        preference: SandboxablePreference::Require,
    }
}
