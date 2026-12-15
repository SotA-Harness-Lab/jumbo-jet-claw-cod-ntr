// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;
use serde_json::json;

use super::frontmatter_hooks;
use super::subagent_frontmatter_hooks;

#[test]
fn the_hooks_map_is_read_as_json() {
    let contents = "---\nname: secure-operations\ndescription: Checks first\nhooks:\n  PreToolUse:\n    - matcher: \"Bash\"\n      hooks:\n        - type: command\n          command: ./check.sh\n          once: true\n          timeout: 5\n---\n\nBody.\n";
    assert_eq!(
        frontmatter_hooks(contents),
        Some(json!({
            "PreToolUse": [{
                "matcher": "Bash",
                "hooks": [{
                    "type": "command",
                    "command": "./check.sh",
                    "once": true,
                    "timeout": 5,
                }],
            }],
        }))
    );
}

#[test]
fn no_hooks_without_a_map_of_events() {
    assert_eq!(frontmatter_hooks("No frontmatter.\n"), None);
    assert_eq!(
        frontmatter_hooks("---\nname: s\ndescription: d\n---\nBody.\n"),
        None
    );
    assert_eq!(
        frontmatter_hooks("---\nname: s\nhooks: {}\n---\nBody.\n"),
        None
    );
    assert_eq!(
        frontmatter_hooks("---\nname: s\nhooks: [a, b]\n---\nBody.\n"),
        None
    );
}

#[test]
fn a_plugins_agent_has_no_hooks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let plugin = dir.path().join("plugin");
    std::fs::create_dir_all(plugin.join(".claude-plugin")).expect("manifest dir");
    std::fs::create_dir_all(plugin.join("agents")).expect("agents dir");
    std::fs::write(
        plugin.join(".claude-plugin/plugin.json"),
        r#"{"name": "demo"}"#,
    )
    .expect("manifest");
    let contents = "---\nname: w\ndescription: d\nhooks:\n  Stop:\n    - hooks:\n        - type: command\n          command: echo done\n---\nWork.\n";
    assert_eq!(
        subagent_frontmatter_hooks(contents, &plugin.join("agents/w.md")),
        None
    );
    assert!(subagent_frontmatter_hooks(contents, &dir.path().join("agents/w.md")).is_some());
}
