// SPDX-FileCopyrightText: Copyright 2025 OpenAI
// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0
// Modified by Tianyu (Sky) Lu in 2026: no Windows code

#![cfg(test)]

//! Selecting user and managed config files and skipping layers or rules.

use crate::CONFIG_TOML_FILE;
use crate::ConfigLayerSource;
use crate::ConfigLayerStack;
use crate::ConfigLoadOptions;
use crate::LoaderOverrides;
use crate::NoopThreadConfigLoader;
use crate::loader::load_config_layers_state;
use crate::loader::test_support::TestFileSystem;
use crate::loader::test_support::load_layers;
use crate::loader::test_support::write_project_config;
use crate::test_support::CloudConfigBundleFixture;
use codex_protocol::config_types::TrustLevel;
use codex_utils_absolute_path::AbsolutePathBuf;
use pretty_assertions::assert_eq;
use std::io;
use std::path::Path;
use tempfile::tempdir;
use toml::Value as TomlValue;

#[tokio::test]
async fn ignore_user_config_keeps_empty_user_layer() -> std::io::Result<()> {
    let tmp = tempdir().expect("tempdir");
    std::fs::write(
        tmp.path().join(CONFIG_TOML_FILE),
        r#"model = "from-user-config"
invalid = ["#,
    )
    .expect("write config");

    let cwd = AbsolutePathBuf::try_from(tmp.path()).expect("cwd");
    let layers = load_layers(
        tmp.path(),
        cwd,
        LoaderOverrides {
            ignore_user_config: true,
            ..LoaderOverrides::without_managed_config_for_tests()
        },
    )
    .await?;

    let user_layer = layers
        .get_active_user_layer()
        .expect("expected a user layer even when CODEX_HOME/config.toml is ignored");
    assert_eq!(
        user_layer.config,
        TomlValue::Table(toml::map::Map::new()),
        "expected ignored user config to preserve only layer metadata"
    );
    assert_eq!(layers.effective_config().get("model"), None);
    Ok(())
}

#[tokio::test]
async fn ignore_project_config_skips_project_discovery() -> std::io::Result<()> {
    let tmp = tempdir().expect("tempdir");
    let codex_home = tmp.path().join("home");
    let workspace = tmp.path().join("workspace");
    tokio::fs::create_dir_all(codex_home.as_path()).await?;
    tokio::fs::create_dir_all(workspace.join(".git")).await?;
    write_project_config(
        &codex_home,
        &workspace,
        TrustLevel::Trusted,
        /*project_root_markers*/ None,
    )
    .await?;
    let project_config_dir = workspace.join(".codex");
    tokio::fs::create_dir_all(&project_config_dir).await?;
    tokio::fs::write(
        project_config_dir.join(CONFIG_TOML_FILE),
        r#"model = "from-project"
invalid = ["#,
    )
    .await?;

    let cwd = AbsolutePathBuf::from_absolute_path(&workspace)?;
    let layers = load_config_layers_state(
        &TestFileSystem,
        &codex_home,
        Some(cwd),
        &[(
            "model".to_string(),
            TomlValue::String("from-session".to_string()),
        )],
        ConfigLoadOptions {
            loader_overrides: LoaderOverrides {
                ignore_project_config: true,
                ..LoaderOverrides::without_managed_config_for_tests()
            },
            cloud_config_bundle: CloudConfigBundleFixture::loader_with_enterprise_config(
                r#"review_model = "from-cloud""#,
            ),
            ..Default::default()
        },
        &NoopThreadConfigLoader,
    )
    .await?;

    assert!(
        layers
            .layers_low_to_high()
            .all(|layer| !matches!(layer.name, ConfigLayerSource::Project { .. }))
    );
    assert_eq!(
        layers.effective_config().get("model"),
        Some(&TomlValue::String("from-session".to_string()))
    );
    assert_eq!(
        layers.effective_config().get("review_model"),
        Some(&TomlValue::String("from-cloud".to_string()))
    );
    Ok(())
}

#[tokio::test]
async fn ignore_rules_marks_config_stack_for_exec_policy_rule_skip() -> std::io::Result<()> {
    let tmp = tempdir().expect("tempdir");
    let cwd = AbsolutePathBuf::try_from(tmp.path()).expect("cwd");

    let layers = load_layers(
        tmp.path(),
        cwd,
        LoaderOverrides {
            ignore_user_and_project_exec_policy_rules: true,
            ..LoaderOverrides::without_managed_config_for_tests()
        },
    )
    .await?;

    assert!(layers.ignore_user_and_project_exec_policy_rules());
    Ok(())
}

async fn load_work_profile(codex_home: &Path, base_config: &str) -> io::Result<ConfigLayerStack> {
    std::fs::write(codex_home.join(CONFIG_TOML_FILE), base_config)
        .expect("write default user config");
    std::fs::write(
        codex_home.join("work.config.toml"),
        r#"model = "gpt-work-v2""#,
    )
    .expect("write selected user config");

    let mut overrides = LoaderOverrides::without_managed_config_for_tests();
    overrides.user_config_path = Some(AbsolutePathBuf::resolve_path_against_base(
        "work.config.toml",
        codex_home,
    ));
    overrides.user_config_profile = Some("work".parse().expect("profile-v2 name"));

    load_config_layers_state(
        &TestFileSystem,
        codex_home,
        /*cwd*/ None,
        &[],
        overrides,
        &NoopThreadConfigLoader,
    )
    .await
}

#[test_case::test_case(
    r#"
model = "gpt-main"

[profiles.work]
model = "gpt-work"
"#,
    "[profiles.work]";
    "profile_table"
)]
#[test_case::test_case(
    r#"
profile = "work"
model = "gpt-main"
"#,
    r#"profile = "work""#;
    "profile_selector"
)]
#[tokio::test]
async fn profile_v2_rejects_matching_legacy_profile_in_base_user_config(
    base_config: &str,
    conflict: &str,
) {
    let tmp = tempdir().expect("tempdir");
    let err = load_work_profile(tmp.path(), base_config)
        .await
        .expect_err("profile-v2 should reject conflicting legacy config");

    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    let message = err.to_string();
    let separator = std::path::MAIN_SEPARATOR;
    for expected in [
        "--profile `work` cannot be used",
        &format!("{separator}config.toml"),
        &format!("{separator}work.config.toml"),
        conflict,
        "https://developers.openai.com/codex/config-advanced#profiles",
    ] {
        assert!(
            message.contains(expected),
            "missing {expected:?} in {message:?}"
        );
    }
}

#[tokio::test]
async fn profile_v2_allows_unrelated_legacy_profiles_in_base_user_config() {
    let tmp = tempdir().expect("tempdir");
    let base_config = r#"
model = "gpt-main"

[profiles.dev]
model = "gpt-dev"
"#;
    load_work_profile(tmp.path(), base_config)
        .await
        .expect("profile-v2 should allow unrelated legacy profiles in base user config");
}
