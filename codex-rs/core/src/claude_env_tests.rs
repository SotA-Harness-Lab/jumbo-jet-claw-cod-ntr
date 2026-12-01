// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;

use pretty_assertions::assert_eq;

use super::apply_settings_env_change;

fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

#[test]
fn an_edit_of_the_settings_env_reaches_later_commands() {
    let at_start = map(&[("CHANGED", "old"), ("REMOVED", "gone"), ("KEPT", "same")]);
    let now = map(&[("CHANGED", "new"), ("KEPT", "same"), ("ADDED", "added")]);
    let mut env = map(&[
        ("CHANGED", "old"),
        ("REMOVED", "gone"),
        ("KEPT", "same"),
        ("PATH", "/bin"),
    ]);

    apply_settings_env_change(&at_start, &now, &mut env);

    assert_eq!(
        env,
        map(&[
            ("CHANGED", "new"),
            ("KEPT", "same"),
            ("ADDED", "added"),
            ("PATH", "/bin"),
        ])
    );
}

#[test]
fn a_value_that_came_from_elsewhere_is_left_alone() {
    let at_start = map(&[("A", "settings"), ("B", "settings")]);
    let now = map(&[("A", "edited")]);
    // Codex's own configuration set both before the settings could.
    let mut env = map(&[("A", "codex"), ("B", "codex")]);

    apply_settings_env_change(&at_start, &now, &mut env);

    assert_eq!(env, map(&[("A", "codex"), ("B", "codex")]));
}
