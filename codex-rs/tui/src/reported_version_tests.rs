// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::fs;

use codex_claude_compat::MOD_CONFIG_FILE;
use codex_claude_compat::ModConfig;
use pretty_assertions::assert_eq;
use wiremock::Mock;
use wiremock::MockServer;
use wiremock::ResponseTemplate;
use wiremock::matchers::method;
use wiremock::matchers::path;

use super::is_release_version;
use super::record_upstream_version;
use super::refresh_upstream_version;

#[test]
fn a_missing_settings_file_is_created_with_the_upstream_version() {
    let tmp = tempfile::tempdir().expect("tempdir");

    assert!(record_upstream_version(tmp.path(), "0.171.0").expect("record"));

    assert_eq!(
        fs::read_to_string(tmp.path().join(MOD_CONFIG_FILE)).expect("read"),
        "[version]\nupstream = \"0.171.0\"\n"
    );
}

#[test]
fn the_upstream_version_is_replaced_and_the_rest_of_the_file_kept() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join(MOD_CONFIG_FILE);
    fs::write(
        &path,
        "# mine\n[claude]\ntools = true # on\n\n[version]\nupstream = \"0.170.0\"\n\n[harness]\nanything = 1\n",
    )
    .expect("write");

    assert!(record_upstream_version(tmp.path(), "0.171.0").expect("record"));

    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        "# mine\n[claude]\ntools = true # on\n\n[version]\nupstream = \"0.171.0\"\n\n[harness]\nanything = 1\n"
    );
    let (config, warning) = ModConfig::load(tmp.path());
    assert_eq!(config.version.reported(), Some("0.171.0"));
    assert_eq!(warning, None);
}

#[test]
fn the_file_is_left_alone_when_it_already_says_so_or_sets_an_override() {
    for contents in [
        "[version]\nupstream = \"0.171.0\"\n",
        "[version]\noverride = \"0.160.0\"\nupstream = \"0.170.0\"\n",
        "version = { override = \"0.160.0\" }\n",
    ] {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join(MOD_CONFIG_FILE);
        fs::write(&path, contents).expect("write");

        assert!(!record_upstream_version(tmp.path(), "0.171.0").expect("record"));

        assert_eq!(fs::read_to_string(&path).expect("read"), contents);
    }
}

#[test]
fn a_file_that_does_not_parse_is_left_alone() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join(MOD_CONFIG_FILE);
    fs::write(&path, "[claude]\ntools = tru\n").expect("write");

    record_upstream_version(tmp.path(), "0.171.0").expect_err("not valid");

    assert_eq!(
        fs::read_to_string(&path).expect("read"),
        "[claude]\ntools = tru\n"
    );
}

#[test]
fn only_a_version_number_counts_as_a_release() {
    assert!(is_release_version("0.171.0"));
    assert!(is_release_version("0.171.0-alpha.11"));
    assert!(!is_release_version("latest"));
    assert!(!is_release_version("0.171"));
    assert!(!is_release_version(""));
}

#[tokio::test]
async fn the_latest_release_is_looked_up_and_recorded() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/latest"))
        .respond_with(
            ResponseTemplate::new(/*s*/ 200)
                .set_body_json(serde_json::json!({"name": "@openai/codex", "version": "0.172.0"})),
        )
        .mount(&server)
        .await;
    let tmp = tempfile::tempdir().expect("tempdir");

    let version =
        refresh_upstream_version(tmp.path().to_path_buf(), format!("{}/latest", server.uri()))
            .await;

    assert_eq!(version.as_deref(), Some("0.172.0"));
    let (config, _) = ModConfig::load(tmp.path());
    assert_eq!(config.version.recorded_upstream(), Some("0.172.0"));
}

#[tokio::test]
async fn an_answer_that_names_no_version_records_nothing() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/latest"))
        .respond_with(
            ResponseTemplate::new(/*s*/ 200).set_body_json(serde_json::json!({"version": "next"})),
        )
        .mount(&server)
        .await;
    let tmp = tempfile::tempdir().expect("tempdir");

    let version =
        refresh_upstream_version(tmp.path().to_path_buf(), format!("{}/latest", server.uri()))
            .await;

    assert_eq!(version, None);
    assert!(!tmp.path().join(MOD_CONFIG_FILE).exists());
}
