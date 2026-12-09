// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use codex_tools::JsonSchema;
use codex_tools::ResponsesApiTool;
use codex_tools::ToolSpec;
use pretty_assertions::assert_eq;

use super::Kept;
use super::kept_or_current;

fn spec(description: &str, parameters: &[&str]) -> ToolSpec {
    ToolSpec::Function(ResponsesApiTool {
        name: "Bash".to_string(),
        description: description.to_string(),
        strict: false,
        defer_loading: None,
        parameters: JsonSchema::object(
            parameters
                .iter()
                .map(|name| (name.to_string(), JsonSchema::string(/*description*/ None)))
                .collect::<BTreeMap<_, _>>(),
            /*required*/ None,
            Some(false.into()),
        ),
        output_schema: None,
    })
}

#[test]
fn a_definition_stays_as_the_window_first_showed_it() {
    let mut kept = Kept::default();
    let first = kept_or_current(&mut kept, "Bash", spec("limit 120000", &["command"]));
    let second = kept_or_current(&mut kept, "Bash", spec("limit 600000", &["command"]));

    assert_eq!(*first, spec("limit 120000", &["command"]));
    assert_eq!(*second, *first);
}

#[test]
fn a_tool_whose_parameters_changed_is_shown_anew() {
    let mut kept = Kept::default();
    kept_or_current(&mut kept, "Bash", spec("one environment", &["command"]));
    let changed = spec("several environments", &["command", "environment_id"]);
    let shown = kept_or_current(&mut kept, "Bash", changed.clone());

    assert_eq!(*shown, changed);
    // The new definition is the one kept from here on.
    let later = kept_or_current(
        &mut kept,
        "Bash",
        spec("edited since", &["command", "environment_id"]),
    );
    assert_eq!(*later, changed);
}

#[test]
fn each_tool_keeps_its_own_definition() {
    let mut kept = Kept::default();
    kept_or_current(&mut kept, "Bash", spec("bash", &["command"]));
    let agent = kept_or_current(&mut kept, "Agent", spec("agent", &["prompt"]));

    assert_eq!(*agent, spec("agent", &["prompt"]));
}

#[test]
fn a_new_window_reads_the_definitions_again() {
    let mut kept = Kept::default();
    kept_or_current(&mut kept, "Bash", spec("before", &["command"]));
    kept = Kept::default();
    let shown = kept_or_current(&mut kept, "Bash", spec("after", &["command"]));

    assert_eq!(*shown, spec("after", &["command"]));
}
