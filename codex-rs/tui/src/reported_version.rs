// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! The Codex version this program reports to the service, from `[version]` of `ccn-config.toml`.
//!
//! A build from source is version `0.0.0`, which the service refuses, so the version reported is
//! read from the fork's settings when the program starts:
//!
//! - `override`, when the user set it: reported as it is, and nothing is looked up.
//! - otherwise `upstream`, the latest official release as the program last recorded it. At every
//!   start from a terminal the latest release is looked up in the background and written back
//!   there, so that the next start reports it without anyone waiting. A start with nobody at it
//!   (a script, the background server) reports what is recorded and looks nothing up.
//! - with neither, the build's own version, and the lookup is made at any start. When the
//!   build's version is `0.0.0`, the user is asked whether to wait for the lookup; a start with
//!   nobody to ask waits for it.

use std::io;
use std::io::IsTerminal;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use codex_claude_compat::MOD_CONFIG_FILE;
use codex_claude_compat::ModConfig;
use codex_http_client::ClientRouteClass;
use codex_http_client::HttpClientFactory;
use codex_http_client::OutboundProxyPolicy;
use codex_http_client::RouteAwareClientPool;
use codex_login::default_client::default_headers;
use serde::Deserialize;
use tokio::task::JoinHandle;

use crate::version::CODEX_CLI_VERSION;

/// Where the latest official Codex release is looked up: the `latest` tag of its npm package,
/// which names stable releases only and has no hourly limit of requests.
const LATEST_UPSTREAM_RELEASE_URL: &str = "https://registry.npmjs.org/@openai%2fcodex/latest";

/// How long a start waits for the lookup when it has no version to report.
const WAIT_FOR_UPSTREAM_VERSION: Duration = Duration::from_secs(15);

/// The version of a build from source.
const SOURCE_BUILD_VERSION: &str = "0.0.0";

#[derive(Deserialize, Debug)]
struct LatestRelease {
    version: String,
}

/// Settles the version this process reports, before anything is sent to the service, and
/// starts the background lookup of the latest official release. Must run inside a Tokio
/// runtime.
pub async fn resolve_at_startup(codex_home: &Path) {
    let (mod_config, _) = ModConfig::load(codex_home);
    let version = &mod_config.version;
    if let Some(override_version) = version.configured_override() {
        codex_http_client::set_reported_client_version(Some(override_version.to_string()));
        return;
    }

    let interactive = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    let recorded = version.recorded_upstream();
    if let Some(upstream) = recorded {
        codex_http_client::set_reported_client_version(Some(upstream.to_string()));
        if !interactive {
            // A start with nobody at it reports what is recorded and looks nothing up.
            return;
        }
    }
    let lookup = tokio::spawn(refresh_upstream_version(
        codex_home.to_path_buf(),
        LATEST_UPSTREAM_RELEASE_URL.to_string(),
    ));
    if recorded.is_some() {
        return;
    }
    if CODEX_CLI_VERSION != SOURCE_BUILD_VERSION {
        // A release build has a version of its own to report meanwhile.
        return;
    }

    crate::i18n::init_from_settings(&mod_config);
    let fetched = if interactive {
        let settings_file = codex_home.join(MOD_CONFIG_FILE).display().to_string();
        let wait = tokio::task::spawn_blocking(move || ask_to_wait(&settings_file))
            .await
            .unwrap_or(true);
        if wait {
            wait_for(lookup).await
        } else if lookup.is_finished() {
            // It came in while the question stood.
            lookup.await.ok().flatten()
        } else {
            return;
        }
    } else {
        wait_for(lookup).await
    };
    match fetched {
        Some(upstream) => codex_http_client::set_reported_client_version(Some(upstream)),
        None => warn_that_nothing_was_fetched(),
    }
}

/// The lookup's result, if it comes within the time a start may wait. A lookup that takes
/// longer goes on in the background and still records what it finds.
async fn wait_for(lookup: JoinHandle<Option<String>>) -> Option<String> {
    tokio::time::timeout(WAIT_FOR_UPSTREAM_VERSION, lookup)
        .await
        .ok()?
        .ok()
        .flatten()
}

#[allow(clippy::print_stderr)]
fn ask_to_wait(settings_file: &str) -> bool {
    eprintln!(
        "{}",
        tr!(
            "No Codex version is recorded in \"{settings_file}\", and a build from source has none of its own: the service refuses version 0.0.0.",
            settings_file
        )
    );
    eprint!(
        "{} ",
        tr!("Wait for the latest version to be fetched from the official release? [Y/n]")
    );
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    if std::io::stdin().read_line(&mut answer).is_err() {
        return true;
    }
    !matches!(answer.trim().to_ascii_lowercase().as_str(), "n" | "no")
}

#[allow(clippy::print_stderr)]
fn warn_that_nothing_was_fetched() {
    eprintln!(
        "{}",
        tr!("Could not fetch the latest Codex version; continuing as version 0.0.0.")
    );
}

/// Looks up the latest official release at `url` and records it in `ccn-config.toml`. Returns
/// the version found, also when recording it failed.
async fn refresh_upstream_version(codex_home: PathBuf, url: String) -> Option<String> {
    let version = match fetch_latest_upstream_version(&url).await {
        Ok(version) => version,
        Err(err) => {
            tracing::warn!("failed to look up the latest Codex release: {err}");
            return None;
        }
    };
    let recorded = {
        let version = version.clone();
        tokio::task::spawn_blocking(move || record_upstream_version(&codex_home, &version)).await
    };
    match recorded {
        Ok(Ok(_)) => {}
        Ok(Err(err)) => tracing::warn!("failed to record the latest Codex release: {err}"),
        Err(err) => tracing::warn!("failed to record the latest Codex release: {err}"),
    }
    Some(version)
}

async fn fetch_latest_upstream_version(url: &str) -> anyhow::Result<String> {
    // Before the configuration is loaded: the proxy is the environment's.
    let client_pool = RouteAwareClientPool::new_without_request_logging(
        HttpClientFactory::new(OutboundProxyPolicy::ReqwestDefault),
        ClientRouteClass::Other,
    );
    let LatestRelease { version } = client_pool
        .get(url)
        .headers(default_headers())
        .send()
        .await?
        .error_for_status()?
        .json::<LatestRelease>()
        .await?;
    let version = version.trim();
    anyhow::ensure!(
        is_release_version(version),
        "the registry named {version:?}, which is not a version"
    );
    Ok(version.to_string())
}

fn is_release_version(version: &str) -> bool {
    semver::Version::parse(version).is_ok()
}

/// Writes `version` as `upstream` under `[version]` of `ccn-config.toml`, leaving the rest of
/// the file as it is. Returns whether the file was written: not when it already says so, nor
/// when `override` is set there by now. A file that does not parse is left alone.
fn record_upstream_version(codex_home: &Path, version: &str) -> io::Result<bool> {
    let path = codex_home.join(MOD_CONFIG_FILE);
    let contents = match std::fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err),
    };
    let mut document = contents
        .parse::<toml_edit::DocumentMut>()
        .map_err(io::Error::other)?;
    let Some(section) = document
        .entry("version")
        .or_insert(toml_edit::table())
        .as_table_like_mut()
    else {
        return Err(io::Error::other(format!(
            "`version` in \"{}\" is not a table",
            path.display()
        )));
    };
    if text_of(section, "override").is_some()
        || text_of(section, "upstream").as_deref() == Some(version)
    {
        return Ok(false);
    }
    section.insert("upstream", toml_edit::value(version));
    write_in_one_step(&path, &document.to_string())?;
    Ok(true)
}

/// The text of `key` in `section`, when it is set to something.
fn text_of(section: &dyn toml_edit::TableLike, key: &str) -> Option<String> {
    section
        .get(key)
        .and_then(toml_edit::Item::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Replaces `path` with `contents` by renaming a finished file over it, so that another process
/// reading the settings meanwhile sees the old file or the new one, never half of one.
fn write_in_one_step(path: &Path, contents: &str) -> io::Result<()> {
    // Through a link, so that settings kept elsewhere and linked here stay a link.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = target
        .parent()
        .ok_or_else(|| io::Error::other(format!("\"{}\" has no directory", target.display())))?;
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(contents.as_bytes())?;
    file.persist(&target).map_err(|err| err.error)?;
    Ok(())
}

#[cfg(test)]
#[path = "reported_version_tests.rs"]
mod tests;
