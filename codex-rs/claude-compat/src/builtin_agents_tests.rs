// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::builtin_agent_files;
use crate::parse_subagent;

#[test]
fn builtin_agents_parse_as_claude_code_s() {
    let agents = builtin_agent_files()
        .into_iter()
        .map(|(file, contents)| (file, parse_subagent(&contents).expect("a subagent")))
        .collect::<Vec<_>>();
    let summary = agents
        .iter()
        .map(|(file, agent)| {
            (
                *file,
                agent.name.as_str(),
                agent.model.as_deref(),
                agent.description.starts_with("Fast agent specialized")
                    || agent.description.starts_with("Software architect"),
                agent.prompt.starts_with("You are a "),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        summary,
        vec![
            ("Explore.md", "Explore", Some("opus"), true, true),
            ("Plan.md", "Plan", None, true, true),
        ]
    );
    for (_, agent) in &agents {
        assert!(!agent.tools.permits("Edit", /*owner*/ None));
        assert!(!agent.tools.permits("Agent", /*owner*/ None));
        assert!(agent.tools.permits("Grep", /*owner*/ None));
    }
}
