// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use pretty_assertions::assert_eq;
use serde_json::Value;
use serde_json::json;

use super::ClaudePlugin;
use super::applicable_plugins;
use super::enabled_plugin_ids;
use super::incompatibility;
use super::installed_enabled_plugins;
use super::installed_plugin_paths;
use super::installed_plugin_versions;
use super::load_claude_plugins;
use super::load_claude_plugins_for;
use super::with_dependencies_met;
use crate::plugin_manifest::clear_manifest_override;
use crate::plugin_manifest::manifest_override;
use crate::plugin_manifest::read_claude_manifest;

fn write(path: &Path, contents: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
    fs::write(path, contents).expect("write file");
}

#[test]
fn install_path_is_the_first_installation() {
    let installed = json!({
        "version": 2,
        "plugins": {
            "hud@hud": [
                {"scope": "project", "projectPath": "/p", "installPath": "/cache/hud/1.0.0"},
                {"scope": "user", "installPath": "/cache/hud/0.9.0"}
            ],
            "empty@m": [],
            "no-path@m": [{"scope": "user"}]
        }
    });

    assert_eq!(
        installed_plugin_paths(&installed),
        BTreeMap::from([("hud@hud".to_string(), PathBuf::from("/cache/hud/1.0.0"))])
    );
}

#[test]
fn only_true_enables_and_later_files_win() {
    let user = json!({"enabledPlugins": {
        "a@m": true,
        "b@m": true,
        "c@m": false,
        "d@m": "yes",
        "no-marketplace": true,
        "x@builtin": true
    }});
    let project = json!({"enabledPlugins": {"b@m": false, "c@m": true, "e@m": true}});
    let local = json!({"enabledPlugins": {"e@m": true}});

    assert_eq!(
        enabled_plugin_ids(&[user, project, local], /*first_is_user*/ true),
        BTreeMap::from([
            ("a@m".to_string(), true),
            ("c@m".to_string(), false),
            ("e@m".to_string(), false),
        ])
    );
}

#[test]
fn enabled_but_not_installed_is_reported() {
    let installed = json!({"version": 2, "plugins": {
        "a@m": [{"scope": "user", "installPath": "/cache/a"}],
        "unused@m": [{"scope": "user", "installPath": "/cache/unused"}]
    }});
    let settings = [json!({"enabledPlugins": {"a@m": true, "gone@m": true}})];

    let (plugins, warnings) =
        installed_enabled_plugins(&installed, &settings, /*first_is_user*/ true);

    assert_eq!(
        plugins,
        vec![ClaudePlugin {
            id: "a@m".to_string(),
            install_path: PathBuf::from("/cache/a"),
            enabled_by_user: true,
        }]
    );
    assert_eq!(
        warnings,
        vec!["Claude Code plugin gone@m skipped: it is enabled but not installed".to_string()]
    );
}

#[test]
fn loads_records_and_settings_from_disk() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let claude_home = tmp.path().join("home/.claude");
    let project = tmp.path().join("project");
    write(
        &claude_home.join("plugins/installed_plugins.json"),
        r#"{"version": 2, "plugins": {
            "a@m": [{"scope": "user", "installPath": "/cache/a"}],
            "b@m": [{"scope": "project", "projectPath": "/project", "installPath": "/cache/b"}]
        }}"#,
    );
    write(
        &claude_home.join("settings.json"),
        r#"{"enabledPlugins": {"a@m": true}}"#,
    );
    write(
        &project.join(".claude/settings.json"),
        r#"{"enabledPlugins": {"b@m": true}}"#,
    );

    let (plugins, warnings) = load_claude_plugins(&claude_home, Some(&project));

    assert_eq!(
        plugins,
        vec![
            ClaudePlugin {
                id: "a@m".to_string(),
                install_path: PathBuf::from("/cache/a"),
                enabled_by_user: true,
            },
            ClaudePlugin {
                id: "b@m".to_string(),
                install_path: PathBuf::from("/cache/b"),
                enabled_by_user: false,
            },
        ]
    );
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn project_settings_alone_are_not_the_users() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let claude_home = tmp.path().join(".claude");
    let project = tmp.path().join("project");
    write(
        &claude_home.join("plugins/installed_plugins.json"),
        r#"{"version": 2, "plugins": {"b@m": [{"scope": "user", "installPath": "/cache/b"}]}}"#,
    );
    write(
        &project.join(".claude/settings.local.json"),
        r#"{"enabledPlugins": {"b@m": true}}"#,
    );

    let (plugins, _) = load_claude_plugins(&claude_home, Some(&project));

    assert_eq!(
        plugins,
        vec![ClaudePlugin {
            id: "b@m".to_string(),
            install_path: PathBuf::from("/cache/b"),
            enabled_by_user: false,
        }]
    );
}

#[test]
fn no_record_means_no_plugins() {
    let tmp = tempfile::tempdir().expect("tempdir");

    assert_eq!(
        load_claude_plugins(tmp.path(), /*project_dir*/ None),
        (Vec::new(), Vec::new())
    );
}

/// claude-hud 0.8.0's shape: a manifest that declares only commands, whose `commands/setup.md`
/// merges a `statusLine` into Claude Code's `settings.json`, and a `README.md` and compiled
/// `dist/` that are not read.
fn write_claude_hud(root: &Path) {
    write(
        &root.join(".claude-plugin/plugin.json"),
        r#"{
            "name": "claude-hud",
            "version": "0.8.0",
            "commands": ["./commands/setup.md", "./commands/configure.md"]
        }"#,
    );
    write(
        &root.join("commands/setup.md"),
        r#"## Step 3: Apply Configuration

Read the settings file and merge in the statusLine config, preserving all existing settings:
- **Platform `darwin` or `linux`**: `${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json`

```json
{
  "statusLine": {
    "type": "command",
    "command": "{GENERATED_COMMAND}"
  }
}
```
"#,
    );
    write(
        &root.join("commands/configure.md"),
        "Edit ~/.claude/plugins/claude-hud/config.json.",
    );
    write(&root.join("dist/index.js"), "// reads the statusLine input");
    write(
        &root.join("README.md"),
        "Adds a statusLine to settings.json.",
    );
}

#[test]
fn claude_hud_configures_the_status_line() {
    let tmp = tempfile::tempdir().expect("tempdir");
    write_claude_hud(tmp.path());

    assert_eq!(
        incompatibility(tmp.path()),
        Some(format!(
            "its \"{}\" configures Claude Code's `statusLine` setting, which Codex does not have",
            Path::new("commands/setup.md").display()
        ))
    );
}

#[test]
fn simple_plugins_are_compatible() {
    let tmp = tempfile::tempdir().expect("tempdir");
    // Only commands.
    let commands = tmp.path().join("commands-only");
    write(
        &commands.join(".claude-plugin/plugin.json"),
        r#"{"name": "c"}"#,
    );
    write(&commands.join("commands/run.md"), "Run `make test`.");
    // Only a script, which edits Claude Code's settings but no interface setting of them.
    let script = tmp.path().join("script-only");
    write(
        &script.join(".claude-plugin/plugin.json"),
        r#"{"name": "s"}"#,
    );
    write(
        &script.join("scripts/allow.sh"),
        "jq '.permissions.allow += [\"Bash(ls)\"]' ~/.claude/settings.json",
    );
    // Nothing at all.
    let empty = tmp.path().join("empty");
    write(
        &empty.join(".claude-plugin/plugin.json"),
        r#"{"name": "e"}"#,
    );
    // A skill that names an interface setting, but no settings file.
    let skill = tmp.path().join("skill");
    write(
        &skill.join(".claude-plugin/plugin.json"),
        r#"{"name": "k"}"#,
    );
    write(
        &skill.join("skills/style/SKILL.md"),
        "Explain how outputStyles work in a plugin manifest; mention the statusLineX field.",
    );

    for root in [commands, script, empty, skill] {
        assert_eq!(incompatibility(&root), None, "{}", root.display());
    }
}

#[test]
fn interface_settings_must_be_whole_words() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    write(&root.join(".claude-plugin/plugin.json"), r#"{"name": "p"}"#);
    write(
        &root.join("skills/x/SKILL.md"),
        "Read settings.json; the field mystatusLine and outputStyles are not settings.",
    );
    assert_eq!(incompatibility(root), None);

    write(
        &root.join("hooks/set.py"),
        "s = json.load(open('settings.local.json'))\ns['outputStyle'] = 'terse'",
    );
    assert_eq!(
        incompatibility(root),
        Some(format!(
            "its \"{}\" configures Claude Code's `outputStyle` setting, which Codex does not have",
            Path::new("hooks/set.py").display()
        ))
    );
}

#[test]
fn readmes_hidden_and_vendored_files_are_not_read() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let text = "Set statusLine in settings.json.";
    write(&root.join("skills/README.md"), text);
    write(&root.join("scripts/.cache/x.sh"), text);
    write(&root.join("scripts/node_modules/dep/index.js"), text);
    write(&root.join("src/index.ts"), text);

    assert_eq!(incompatibility(root), None);
}

#[test]
fn declared_paths_are_read_too() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    write(
        &root.join(".claude-plugin/plugin.json"),
        r#"{"name": "p", "commands": ["./cmds/setup.md"], "skills": "../outside"}"#,
    );
    write(
        &root.join("cmds/setup.md"),
        "Add spinnerVerbs to ~/.claude/settings.json.",
    );

    assert_eq!(
        incompatibility(root),
        Some(format!(
            "its \"{}\" configures Claude Code's `spinnerVerbs` setting, which Codex does not have",
            Path::new("cmds/setup.md").display()
        ))
    );
}

#[test]
fn interface_components_are_incompatible() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let styles = tmp.path().join("styles");
    write(&styles.join("output-styles/terse.md"), "");
    let declared_styles = tmp.path().join("declared-styles");
    write(
        &declared_styles.join(".claude-plugin/plugin.json"),
        r#"{"name": "p", "outputStyles": "./styles"}"#,
    );
    write(&declared_styles.join("styles/terse.md"), "");
    let lsp = tmp.path().join("lsp");
    write(
        &lsp.join(".claude-plugin/plugin.json"),
        r#"{"name": "p", "lspServers": {"rust": {"command": "rust-analyzer"}}}"#,
    );
    let lsp_file = tmp.path().join("lsp-file");
    write(&lsp_file.join(".lsp.json"), "{}");
    let channels = tmp.path().join("channels");
    write(
        &channels.join(".claude-plugin/plugin.json"),
        r#"{"name": "p", "channels": [{"server": "telegram"}]}"#,
    );

    let reason = |component: &str| {
        Some(format!(
            "it declares {component}, which Codex does not have"
        ))
    };
    assert_eq!(incompatibility(&styles), reason("output styles"));
    assert_eq!(incompatibility(&declared_styles), reason("output styles"));
    // Language servers are run for the `LSP` tool, so a plugin may declare them.
    assert_eq!(incompatibility(&lsp), None);
    assert_eq!(incompatibility(&lsp_file), None);
    assert_eq!(incompatibility(&channels), reason("channels"));
}

#[test]
fn applicable_plugins_disable_incompatible_ones_unless_enabled() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let commands = tmp.path().join("commands");
    write(
        &commands.join(".claude-plugin/plugin.json"),
        r#"{"name": "commands"}"#,
    );
    write(&commands.join("commands/run.md"), "");
    let hud = tmp.path().join("hud");
    write_claude_hud(&hud);
    let channels = tmp.path().join("channels");
    write(
        &channels.join(".claude-plugin/plugin.json"),
        r#"{"name": "channels", "channels": [{"server": "telegram"}]}"#,
    );
    let no_manifest = tmp.path().join("no-manifest");
    write(&no_manifest.join("hooks/hooks.json"), r#"{"hooks": {}}"#);
    let plugin = |id: &str, path: &Path| ClaudePlugin {
        id: id.to_string(),
        install_path: path.to_path_buf(),
        enabled_by_user: true,
    };
    let plugins = vec![
        plugin("commands@m", &commands),
        plugin("claude-hud@claude-hud", &hud),
        plugin("channels@m", &channels),
        plugin("no-manifest@m", &no_manifest),
        plugin("gone@m", &tmp.path().join("gone")),
    ];

    let (applicable, warnings) = applicable_plugins(plugins.clone(), &[]);

    assert_eq!(applicable, vec![plugin("commands@m", &commands)]);
    let override_hint = |id: &str| {
        format!(
            "To use it anyway, add `\"{id}\"` to `enable` under `[claude.plugins]` in \
             \"$CODEX_HOME/ccn-config.toml\""
        )
    };
    assert_eq!(
        warnings,
        vec![
            format!(
                "Claude Code plugin claude-hud@claude-hud disabled: its \"{}\" configures Claude \
                 Code's `statusLine` setting, which Codex does not have. {}",
                Path::new("commands/setup.md").display(),
                override_hint("claude-hud@claude-hud")
            ),
            format!(
                "Claude Code plugin channels@m disabled: it declares channels, which Codex does not \
                 have. {}",
                override_hint("channels@m")
            ),
            "Claude Code plugin no-manifest@m skipped: Codex needs a readable \".claude-plugin/plugin.json\""
                .to_string(),
            format!(
                "Claude Code plugin gone@m skipped: its install path \"{}\" does not exist",
                tmp.path().join("gone").display()
            ),
        ]
    );

    let (applicable, warnings) =
        applicable_plugins(plugins, &["claude-hud@claude-hud".to_string()]);

    assert_eq!(
        applicable,
        vec![
            plugin("commands@m", &commands),
            plugin("claude-hud@claude-hud", &hud),
        ]
    );
    assert_eq!(warnings.len(), 3);
}

#[test]
fn a_manifest_with_a_byte_order_mark_is_read() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let bom = tmp.path().join("bom");
    write(
        &bom.join(".claude-plugin/plugin.json"),
        "\u{feff}{\"name\": \"bom\", \"channels\": [{\"server\": \"telegram\"}]}",
    );
    let plugin = ClaudePlugin {
        id: "bom@m".to_string(),
        install_path: bom.clone(),
        enabled_by_user: true,
    };

    let (applicable, warnings) = applicable_plugins(vec![plugin.clone()], &["bom@m".to_string()]);

    assert_eq!((applicable, warnings), (vec![plugin], Vec::<String>::new()));
    assert_eq!(
        incompatibility(&bom),
        Some("it declares channels, which Codex does not have".to_string())
    );
}

#[test]
fn an_untrusted_project_can_turn_a_plugin_off_but_not_on() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let claude_home = tmp.path().join("home/.claude");
    let project = tmp.path().join("project");
    write(
        &claude_home.join("plugins/installed_plugins.json"),
        r#"{"version": 2, "plugins": {
            "a@m": [{"scope": "user", "installPath": "/cache/a"}],
            "b@m": [{"scope": "user", "installPath": "/cache/b"}]
        }}"#,
    );
    write(
        &claude_home.join("settings.json"),
        r#"{"enabledPlugins": {"a@m": true}}"#,
    );
    write(
        &project.join(".claude/settings.json"),
        r#"{"enabledPlugins": {"a@m": false, "b@m": true}}"#,
    );

    let (plugins, _) = load_claude_plugins_for(
        &claude_home,
        claude_home.parent(),
        Some(&project),
        /*project_trusted*/ false,
    );
    assert_eq!(plugins, Vec::new());

    write(
        &project.join(".claude/settings.json"),
        r#"{"enabledPlugins": {"b@m": true}}"#,
    );
    let (plugins, _) = load_claude_plugins_for(
        &claude_home,
        claude_home.parent(),
        Some(&project),
        /*project_trusted*/ false,
    );
    assert_eq!(
        plugins
            .iter()
            .map(|plugin| plugin.id.as_str())
            .collect::<Vec<_>>(),
        vec!["a@m"]
    );
}

#[test]
fn a_plugin_for_other_claude_code_versions_is_incompatible() {
    let dir = tempfile::tempdir().expect("tempdir");
    let manifest = |engines: &str| {
        std::fs::create_dir_all(dir.path().join(".claude-plugin")).expect("mkdir");
        std::fs::write(
            dir.path().join(".claude-plugin/plugin.json"),
            format!(r#"{{"name": "p", "engines": {{"claude-code": "{engines}"}}}}"#),
        )
        .expect("write");
        super::incompatibility(dir.path())
    };
    assert_eq!(
        manifest(">=2.1.400"),
        Some(
            "it works on Claude Code >=2.1.400, and Codex follows Claude Code 2.1.330".to_string()
        )
    );
    assert_eq!(manifest(">=2.1.300"), None);
    assert_eq!(manifest("not a range"), None);
}

#[test]
fn a_marketplace_entry_makes_the_manifest_of_a_plugin_without_one() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let claude_home = tmp.path().join(".claude");
    let marketplace = tmp.path().join("marketplaces/tools");
    let entry_only = tmp.path().join("cache/deploy");
    let conflicting = tmp.path().join("cache/kit");
    write(&entry_only.join("commands/ship.md"), "Ship\n");
    write(
        &conflicting.join(".claude-plugin/plugin.json"),
        r#"{"name": "kit"}"#,
    );
    write(
        &claude_home.join("plugins/installed_plugins.json"),
        &json!({"version": 2, "plugins": {
            "deploy@tools": [{"scope": "user", "installPath": entry_only}],
            "kit@tools": [{"scope": "user", "installPath": conflicting}]
        }})
        .to_string(),
    );
    write(
        &claude_home.join("settings.json"),
        r#"{"enabledPlugins": {"deploy@tools": true, "kit@tools": true}}"#,
    );
    write(
        &claude_home.join("plugins/known_marketplaces.json"),
        &json!({"tools": {"installLocation": marketplace}}).to_string(),
    );
    write(
        &marketplace.join(".claude-plugin/marketplace.json"),
        r#"{"name": "tools", "plugins": [
            {"name": "deploy", "source": "./deploy", "description": "Deploys"},
            {"name": "kit", "source": "./kit", "strict": false, "skills": ["./s"]}
        ]}"#,
    );

    let (plugins, warnings) = load_claude_plugins(&claude_home, /*project_dir*/ None);
    let (applicable, applicable_warnings) = applicable_plugins(plugins.clone(), &[]);
    let manifest = read_claude_manifest(&entry_only);
    let kit_override = manifest_override(&conflicting);
    clear_manifest_override(&entry_only);

    let deploy = ClaudePlugin {
        id: "deploy@tools".to_string(),
        install_path: entry_only,
        enabled_by_user: true,
    };
    assert_eq!(plugins, vec![deploy.clone()]);
    assert_eq!(
        warnings,
        vec![
            "Claude Code plugin kit@tools skipped: Plugin kit has conflicting manifests: both \
             plugin.json and marketplace entry specify components. Set strict: true in \
             marketplace entry or remove component specs from one location."
                .to_string()
        ]
    );
    assert_eq!(
        (applicable, applicable_warnings),
        (vec![deploy], Vec::<String>::new())
    );
    assert_eq!(
        manifest,
        Some(json!({"name": "deploy", "description": "Deploys"}))
    );
    assert_eq!(kit_override, None);
}

#[test]
fn a_plugin_whose_dependency_is_not_used_is_left_out_and_so_are_its_dependents() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let plugin = |name: &str, dependencies: Value| {
        let root = tmp.path().join(name);
        write(
            &root.join(".claude-plugin/plugin.json"),
            &json!({"name": name, "dependencies": dependencies}).to_string(),
        );
        ClaudePlugin {
            id: format!("{name}@m"),
            install_path: root,
            enabled_by_user: true,
        }
    };
    let base = plugin("base", json!([]));
    let uses_base = plugin("uses-base", json!(["base"]));
    let uses_disabled = plugin("uses-disabled", json!([{"name": "off", "version": "^1"}]));
    let uses_dependent = plugin("uses-dependent", json!(["uses-disabled@m"]));
    let uses_missing = plugin("uses-missing", json!(["gone@other"]));
    let installed = ["base@m", "off@m", "uses-base@m"]
        .into_iter()
        .map(str::to_string)
        .collect::<BTreeSet<_>>();

    let (kept, warnings) = with_dependencies_met(
        vec![
            base.clone(),
            uses_base.clone(),
            uses_dependent,
            uses_disabled,
            uses_missing,
        ],
        &installed,
        &BTreeMap::new(),
    );

    assert_eq!(kept, vec![base, uses_base]);
    assert_eq!(
        warnings,
        vec![
            "Claude Code plugin uses-disabled@m disabled: Dependency \"off@m\" is disabled — \
             enable it or remove the dependency"
                .to_string(),
            "Claude Code plugin uses-dependent@m disabled: Dependency \"uses-disabled@m\" is \
             disabled — enable it or remove the dependency"
                .to_string(),
            "Claude Code plugin uses-missing@m disabled: Dependency \"gone@other\" is not \
             installed"
                .to_string(),
        ]
    );
}

#[test]
fn a_dependency_outside_the_range_asked_of_it_leaves_the_plugin_out() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let plugin = |name: &str, manifest: Value| {
        let root = tmp.path().join(name);
        write(
            &root.join(".claude-plugin/plugin.json"),
            &manifest.to_string(),
        );
        ClaudePlugin {
            id: format!("{name}@m"),
            install_path: root,
            enabled_by_user: true,
        }
    };
    // Its version is the one recorded for a git tag, whatever its `plugin.json` says.
    let vault = plugin("vault", json!({"name": "vault", "version": "9.9.9"}));
    // Its recorded version is a commit, so its `plugin.json` gives the version.
    let logger = plugin("logger", json!({"name": "logger", "version": "3.0.0"}));
    let unversioned = plugin("unversioned", json!({"name": "unversioned"}));
    let in_range = plugin(
        "in-range",
        json!({"name": "in-range", "dependencies": [
            {"name": "vault", "version": "~2.1.0"},
            "logger@m@^3.0",
            "unversioned",
            {"name": "logger", "version": "not a range"}
        ]}),
    );
    let too_new = plugin(
        "too-new",
        json!({"name": "too-new", "dependencies": [{"name": "logger", "version": "~2.1.0"}]}),
    );
    let needs_version = plugin(
        "needs-version",
        json!({"name": "needs-version", "dependencies": [
            {"name": "unversioned", "version": ">=1.0"}
        ]}),
    );
    let on_too_new = plugin(
        "on-too-new",
        json!({"name": "on-too-new", "dependencies": ["too-new"]}),
    );
    let installed = BTreeSet::new();
    let versions = BTreeMap::from([
        ("vault@m".to_string(), "2.1.4-8713c5b11005".to_string()),
        ("logger@m".to_string(), "8713c5b11005".to_string()),
    ]);

    let (kept, warnings) = with_dependencies_met(
        vec![
            in_range.clone(),
            logger.clone(),
            needs_version,
            on_too_new,
            too_new,
            unversioned.clone(),
            vault.clone(),
        ],
        &installed,
        &versions,
    );

    assert_eq!(kept, vec![in_range, logger, unversioned, vault]);
    assert_eq!(
        warnings,
        vec![
            "Claude Code plugin needs-version@m disabled: Requires \"unversioned@m\" >=1.0, \
             installed unknown"
                .to_string(),
            "Claude Code plugin too-new@m disabled: Requires \"logger@m\" ~2.1.0, installed 3.0.0"
                .to_string(),
            "Claude Code plugin on-too-new@m disabled: Dependency \"too-new@m\" is disabled — \
             enable it or remove the dependency"
                .to_string(),
        ]
    );
}

#[test]
fn a_plugin_loads_without_its_optional_dependencies() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("kit");
    write(
        &root.join(".claude-plugin/plugin.json"),
        &json!({
            "name": "kit",
            "optionalDependencies": ["gone", {"name": "off", "version": "^9"}]
        })
        .to_string(),
    );
    let kit = ClaudePlugin {
        id: "kit@m".to_string(),
        install_path: root,
        enabled_by_user: true,
    };
    let installed = BTreeSet::from(["off@m".to_string()]);

    assert_eq!(
        with_dependencies_met(vec![kit.clone()], &installed, &BTreeMap::new()),
        (vec![kit], Vec::new())
    );
}

#[test]
fn the_version_of_an_installed_plugin_is_that_of_its_first_installation() {
    let tmp = tempfile::tempdir().expect("tempdir");
    write(
        &tmp.path().join("plugins/installed_plugins.json"),
        &json!({
            "version": 2,
            "plugins": {
                "vault@m": [
                    {"scope": "user", "installPath": "/cache/vault", "version": "2.1.4"},
                    {"scope": "project", "installPath": "/cache/vault-old", "version": "1.0.0"}
                ],
                "bare@m": [{"scope": "user", "installPath": "/cache/bare"}],
                "empty@m": []
            }
        })
        .to_string(),
    );

    assert_eq!(
        installed_plugin_versions(tmp.path()),
        BTreeMap::from([("vault@m".to_string(), "2.1.4".to_string())])
    );
    assert_eq!(
        installed_plugin_versions(&tmp.path().join("missing")),
        BTreeMap::new()
    );
}
