// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: removed Windows-only code

//! Chooses whether to prefer device authorization in the current process.

pub async fn prefer_device_login() -> bool {
    if codex_terminal_detection::is_ssh_session()
        || cfg!(target_os = "linux")
            && !["DISPLAY", "WAYLAND_DISPLAY"]
                .iter()
                .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
    {
        return true;
    }
    !tokio::task::spawn_blocking(webbrowser::Browser::is_available)
        .await
        .unwrap_or(false)
}
