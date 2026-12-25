// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use codex_protocol::SessionId;
use codex_protocol::ThreadId;
use pretty_assertions::assert_eq;

use super::RunningForks;

#[test]
fn a_skills_background_agents_are_kept_by_session_until_they_end() {
    let forks = RunningForks::default();
    let session = SessionId::new();
    let other_session = SessionId::new();
    let first = ThreadId::new();
    let second = ThreadId::new();

    assert_eq!(forks.started_for(session, "review"), Vec::<ThreadId>::new());

    forks.started(session, "review", first);
    forks.started(session, "review", second);
    assert_eq!(forks.started_for(session, "review"), vec![first, second]);
    assert_eq!(forks.started_for(session, "deploy"), Vec::<ThreadId>::new());
    assert_eq!(
        forks.started_for(other_session, "review"),
        Vec::<ThreadId>::new()
    );

    let ended: [ThreadId; 1] = [first];
    forks.ended(session, "review", &ended);
    assert_eq!(forks.started_for(session, "review"), vec![second]);

    let ended: [ThreadId; 1] = [second];
    forks.ended(session, "review", &ended);
    assert_eq!(forks.started_for(session, "review"), Vec::<ThreadId>::new());
    // The skill went with its last agent.
    assert!(forks.agents.lock().expect("lock").is_empty());
}
