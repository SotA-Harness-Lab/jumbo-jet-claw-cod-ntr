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

    apply_settings_env_change(&at_start, &now, &HashMap::new(), &mut env);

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
fn an_edit_wins_over_the_policy_set_of_codex() {
    let at_start = map(&[("CHANGED", "settings")]);
    let now = map(&[("CHANGED", "edited"), ("ADDED", "settings")]);
    let codex_set = map(&[("CHANGED", "codex"), ("ADDED", "codex")]);
    // The settings won for CHANGED at the start; ADDED was Codex's alone.
    let mut env = map(&[("CHANGED", "settings"), ("ADDED", "codex")]);

    apply_settings_env_change(&at_start, &now, &codex_set, &mut env);

    assert_eq!(env, map(&[("CHANGED", "edited"), ("ADDED", "settings")]));
}

#[test]
fn a_variable_the_settings_no_longer_set_goes_back_to_the_policy_set() {
    let at_start = map(&[("BOTH", "settings"), ("SETTINGS_ONLY", "settings")]);
    let now = map(&[]);
    let codex_set = map(&[("BOTH", "codex")]);
    let mut env = map(&[("BOTH", "settings"), ("SETTINGS_ONLY", "settings")]);

    apply_settings_env_change(&at_start, &now, &codex_set, &mut env);

    assert_eq!(env, map(&[("BOTH", "codex")]));
}

#[test]
fn a_variable_the_edit_left_as_it_was_is_not_touched() {
    let at_start = map(&[("SAME", "settings"), ("REMOVED", "settings")]);
    let now = map(&[("SAME", "settings")]);
    // Something after the policy gave both another value.
    let mut env = map(&[("SAME", "elsewhere"), ("REMOVED", "elsewhere")]);

    apply_settings_env_change(&at_start, &now, &HashMap::new(), &mut env);

    assert_eq!(env, map(&[("SAME", "elsewhere"), ("REMOVED", "elsewhere")]));
}
