// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::time::Duration;
use std::time::Instant;

use crossterm::event::Event;
use crossterm::event::KeyCode;
use crossterm::event::KeyEvent;
use crossterm::event::KeyEventKind;
use crossterm::event::KeyModifiers;
use pretty_assertions::assert_eq;

use super::*;

const GRACE: Duration = Duration::from_secs(2);

fn ctrl_c(kind: KeyEventKind) -> Event {
    let mut key = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    key.kind = kind;
    Event::Key(key)
}

#[test]
fn only_a_ctrl_c_press_counts() {
    assert!(is_ctrl_c(&ctrl_c(KeyEventKind::Press)));
    assert!(!is_ctrl_c(&ctrl_c(KeyEventKind::Release)));
    assert!(!is_ctrl_c(&Event::Key(KeyEvent::new(
        KeyCode::Char('c'),
        KeyModifiers::NONE
    ))));
}

#[test]
fn a_double_press_the_interface_never_takes_ends_the_process_after_the_grace() {
    let start = Instant::now();
    let mut watch = EscapeWatch::new(GRACE);
    watch.on_ctrl_c(/*seq*/ 0, start);
    assert!(!watch.should_force_exit(start + GRACE * 2, |_| Some(true)));
    let second = start + Duration::from_millis(400);
    watch.on_ctrl_c(/*seq*/ 1, second);
    assert!(!watch.should_force_exit(second + GRACE / 2, |_| Some(true)));
    assert!(watch.should_force_exit(second + GRACE, |_| Some(true)));
}

#[test]
fn a_busy_input_state_does_not_hold_back_the_exit() {
    let start = Instant::now();
    let mut watch = EscapeWatch::new(GRACE);
    watch.on_ctrl_c(/*seq*/ 0, start);
    watch.on_ctrl_c(/*seq*/ 1, start);
    assert!(watch.should_force_exit(start + GRACE, |_| None));
}

#[test]
fn presses_further_apart_than_the_quit_window_are_not_a_double_press() {
    let start = Instant::now();
    let mut watch = EscapeWatch::new(GRACE);
    watch.on_ctrl_c(/*seq*/ 0, start);
    let late = start + QUIT_SHORTCUT_TIMEOUT + Duration::from_millis(1);
    watch.on_ctrl_c(/*seq*/ 1, late);
    assert!(!watch.should_force_exit(late + GRACE * 2, |_| Some(true)));
}

#[test]
fn an_interface_that_takes_the_second_press_handles_ctrl_c_itself() {
    let start = Instant::now();
    let mut watch = EscapeWatch::new(GRACE);
    watch.on_ctrl_c(/*seq*/ 0, start);
    watch.on_ctrl_c(/*seq*/ 1, start + Duration::from_millis(100));
    assert!(!watch.should_force_exit(start + GRACE * 3, |seq| Some(seq != 1)));
    // Pressing on after the interface recovered arms the watch again.
    let again = start + GRACE * 3;
    watch.on_ctrl_c(/*seq*/ 2, again);
    watch.on_ctrl_c(/*seq*/ 3, again + Duration::from_millis(100));
    assert!(watch.should_force_exit(again + Duration::from_millis(100) + GRACE, |_| Some(true)));
}

#[test]
fn more_presses_do_not_move_the_deadline() {
    let start = Instant::now();
    let mut watch = EscapeWatch::new(GRACE);
    for (seq, millis) in [(0, 0), (1, 300), (2, 600), (3, 900), (4, 1_200)] {
        watch.on_ctrl_c(seq, start + Duration::from_millis(millis));
    }
    assert!(watch.should_force_exit(start + Duration::from_millis(300) + GRACE, |_| Some(true)));
}

#[test]
fn the_notice_names_how_to_get_back_to_the_session() {
    let stopped =
        "jjcn was not responding and was stopped after Ctrl+C was pressed twice.".to_string();
    assert_eq!(forced_exit_notice(None), vec![stopped.clone()]);

    let directory = tempfile::tempdir().expect("temporary directory");
    let saved = directory.path().join("saved.jsonl");
    std::fs::write(&saved, "{}\n").expect("write the session file");
    let unsaved = directory.path().join("unsaved.jsonl");
    let target =
        |rollout_path: &std::path::Path, reconnect_command: Option<Vec<String>>| ResumeTarget {
            thread_id: "thread-1".to_string(),
            rollout_path: Some(rollout_path.to_path_buf()),
            reconnect_command,
        };
    assert_eq!(
        forced_exit_notice(Some(&target(&saved, None))),
        vec![
            stopped.clone(),
            "To continue this session, run:".to_string(),
            "  jjcn resume thread-1".to_string(),
        ]
    );
    assert_eq!(
        forced_exit_notice(Some(&target(&unsaved, None))),
        vec![stopped.clone()]
    );
    assert_eq!(
        forced_exit_notice(Some(&target(&unsaved, Some(vec!["jjcn".to_string()])))),
        vec![
            stopped,
            "To reconnect, run:".to_string(),
            "  jjcn resume thread-1".to_string(),
        ]
    );
}

#[test]
fn a_bounded_step_reports_failure_and_does_not_wait_past_its_limit() {
    assert!(run_bounded("ok", Duration::from_secs(5), || Ok(())));
    assert!(!run_bounded("fails", Duration::from_secs(5), || Err(
        std::io::Error::other("failed")
    )));
    let started = Instant::now();
    assert!(!run_bounded("stuck", Duration::from_millis(50), || {
        std::thread::sleep(Duration::from_secs(5));
        Ok(())
    }));
    assert!(started.elapsed() < Duration::from_secs(4));
}
