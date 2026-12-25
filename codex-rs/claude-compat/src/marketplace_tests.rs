// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::fs;
use std::path::Path;

use pretty_assertions::assert_eq;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::EntryManifest;
use super::entry_manifest;
use super::manifest_dependencies;
use super::manifest_dependency_ranges;
use super::marketplace_entry;
use crate::plugin_manifest::EntryHooks;

fn write(path: &Path, contents: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
    fs::write(path, contents).expect("write file");
}

fn entry(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(entry) => entry,
        other => panic!("not an object: {other}"),
    }
}

/// The manifest and hooks an override holds, the manifest parsed.
fn overridden(resolved: EntryManifest) -> (Value, Option<EntryHooks>) {
    match resolved {
        EntryManifest::Override(manifest) => (
            serde_json::from_str(&manifest.manifest).expect("manifest parses"),
            manifest.hooks,
        ),
        other => panic!("not an override: {other:?}"),
    }
}

#[test]
fn the_entry_is_the_manifest_of_a_plugin_without_one() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("deploy");
    write(&root.join("commands/ship.md"), "Ship\n");
    let stop = json!({"Stop": [{"hooks": [{"type": "command", "command": "echo stop"}]}]});

    let (manifest, hooks) = overridden(entry_manifest(
        &root,
        &entry(json!({
            "name": "deploy",
            "source": "./deploy",
            "strict": false,
            "description": "Deploys",
            "commands": ["./extra"],
            "mcpServers": {"db": {"command": "db-server"}},
            "hooks": stop,
            "dependencies": ["audit"]
        })),
    ));

    assert_eq!(
        manifest,
        json!({
            "name": "deploy",
            "description": "Deploys",
            "commands": ["./commands", "./extra"],
            "mcpServers": {"db": {"command": "db-server"}},
            "dependencies": ["audit"]
        })
    );
    assert_eq!(hooks, Some(EntryHooks::ReplaceAll(stop)));
}

#[test]
fn a_strict_entry_adds_its_components_to_the_plugin_json() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("kit");
    write(
        &root.join(".claude-plugin/plugin.json"),
        r#"{"name": "kit", "skills": "./own", "commands": {"x": {"source": "./x.md"}}}"#,
    );
    fs::create_dir_all(root.join("agents")).expect("agents dir");
    let pre = json!({"PreToolUse": [{"hooks": [{"type": "command", "command": "echo pre"}]}]});

    let (manifest, hooks) = overridden(entry_manifest(
        &root,
        &entry(json!({
            "name": "kit",
            "source": "./kit",
            "description": "not applied",
            "mcpServers": {"db": {"command": "db-server"}},
            "skills": ["./more"],
            "agents": "./extra-agents",
            "commands": ["./y.md", "./dir"],
            "hooks": pre
        })),
    ));

    assert_eq!(
        manifest,
        json!({
            "name": "kit",
            "skills": ["./own", "./more"],
            "agents": ["./agents", "./extra-agents"],
            "commands": {
                "x": {"source": "./x.md"},
                "y": {"source": "./y.md"},
                "./dir": {"source": "./dir"}
            }
        })
    );
    assert_eq!(hooks, Some(EntryHooks::ReplaceEvents(pre)));
}

#[test]
fn a_non_strict_entry_with_components_conflicts_with_the_plugin_json() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("kit");
    write(
        &root.join(".claude-plugin/plugin.json"),
        r#"{"name": "kit"}"#,
    );

    assert_eq!(
        entry_manifest(
            &root,
            &entry(json!({"name": "kit", "strict": false, "commands": ["./c"]}))
        ),
        EntryManifest::Conflict(
            "Plugin kit has conflicting manifests: both plugin.json and marketplace entry \
             specify components. Set strict: true in marketplace entry or remove component \
             specs from one location."
                .to_string()
        )
    );
    // Without components there is nothing to combine, strict or not.
    assert_eq!(
        entry_manifest(
            &root,
            &entry(json!({"name": "kit", "strict": false, "description": "d"}))
        ),
        EntryManifest::Unchanged
    );
}

#[test]
fn a_codex_manifest_keeps_the_entry_out() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("kit");
    write(
        &root.join(".codex-plugin/plugin.json"),
        r#"{"name": "kit"}"#,
    );

    assert_eq!(
        entry_manifest(&root, &entry(json!({"name": "kit", "commands": ["./c"]}))),
        EntryManifest::Unchanged
    );
}

#[test]
fn the_entry_is_found_through_the_known_marketplaces() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let claude_home = tmp.path().join(".claude");
    let marketplace = tmp.path().join("marketplaces/tools");
    let single_file = tmp.path().join("marketplaces/remote.json");
    write(
        &claude_home.join("plugins/known_marketplaces.json"),
        &json!({
            "tools": {"source": {"source": "github", "repo": "o/tools"},
                      "installLocation": marketplace},
            "remote": {"source": {"source": "url", "url": "https://example.com/m.json"},
                       "installLocation": single_file}
        })
        .to_string(),
    );
    write(
        &marketplace.join(".claude-plugin/marketplace.json"),
        r#"{"name": "tools", "plugins": [
            {"name": "other", "source": "./other"},
            {"name": "deploy", "source": "./deploy", "commands": ["./c"]}
        ]}"#,
    );
    write(
        &single_file,
        r#"{"name": "remote", "plugins": [{"name": "lint", "source": "./lint"}]}"#,
    );

    assert_eq!(
        marketplace_entry(&claude_home, "deploy@tools"),
        Some(entry(
            json!({"name": "deploy", "source": "./deploy", "commands": ["./c"]})
        ))
    );
    assert_eq!(
        marketplace_entry(&claude_home, "lint@remote"),
        Some(entry(json!({"name": "lint", "source": "./lint"})))
    );
    assert_eq!(marketplace_entry(&claude_home, "missing@tools"), None);
    assert_eq!(marketplace_entry(&claude_home, "deploy@unknown"), None);
}

#[test]
fn dependencies_take_the_declaring_plugins_marketplace() {
    let manifest = json!({"dependencies": [
        "audit",
        "vault@shared",
        "pinned@m@^1.2",
        {"name": "db", "version": "~2.1.0"},
        {"name": "cache", "marketplace": "shared"},
        {"version": "1"},
        7
    ]});

    assert_eq!(
        manifest_dependencies(&manifest, "deploy@tools"),
        vec![
            "audit@tools".to_string(),
            "vault@shared".to_string(),
            "pinned@m".to_string(),
            "db@tools".to_string(),
            "cache@shared".to_string(),
        ]
    );
    assert_eq!(
        manifest_dependencies(&json!({}), "deploy@tools"),
        Vec::<String>::new()
    );
}

#[test]
fn a_dependency_comes_with_the_range_it_asks_for_and_optional_ones_are_left_out() {
    let manifest = json!({
        "dependencies": [
            "audit",
            "pinned@m@^1.2",
            {"name": "db", "version": "~2.1.0"},
            {"name": "cache", "marketplace": "shared", "version": " "},
            {"name": "queue", "version": 3}
        ],
        "optionalDependencies": ["extras", {"name": "themes", "version": "^1"}]
    });

    assert_eq!(
        manifest_dependency_ranges(&manifest, "deploy@tools"),
        vec![
            ("audit@tools".to_string(), None),
            ("pinned@m".to_string(), Some("^1.2".to_string())),
            ("db@tools".to_string(), Some("~2.1.0".to_string())),
            ("cache@shared".to_string(), None),
            ("queue@tools".to_string(), None),
        ]
    );
}
