// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The client version this process reports to the service.
//!
//! A build from source is version `0.0.0`, which the service treats as an unknown client: the
//! models endpoint offers it only a few models, and the responses endpoint refuses every model
//! for a ChatGPT account. The version to report in its place comes from the fork's settings
//! (`[version]` of `ccn-config.toml`) and is set here once, when the program starts, for the
//! crates that send it and cannot read the settings themselves.

use std::sync::PoisonError;
use std::sync::RwLock;

static REPORTED_CLIENT_VERSION: RwLock<Option<String>> = RwLock::new(None);

/// Sets the version this process reports from now on; `None` goes back to the build's own.
pub fn set_reported_client_version(version: Option<String>) {
    *REPORTED_CLIENT_VERSION
        .write()
        .unwrap_or_else(PoisonError::into_inner) = version;
}

/// The version to report to the service: the one set at startup, or else the build's own
/// (`CARGO_PKG_VERSION`, which every crate of the workspace shares).
pub fn reported_client_version() -> String {
    REPORTED_CLIENT_VERSION
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    // One test, since the version is process-wide and tests run side by side.
    #[test]
    fn reports_the_version_set_and_else_the_builds_own() {
        assert_eq!(reported_client_version(), env!("CARGO_PKG_VERSION"));

        set_reported_client_version(Some("0.171.0".to_string()));
        assert_eq!(reported_client_version(), "0.171.0");

        set_reported_client_version(None);
        assert_eq!(reported_client_version(), env!("CARGO_PKG_VERSION"));
    }
}
