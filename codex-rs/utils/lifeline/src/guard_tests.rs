// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::*;

fn alive(_group: libc::pid_t) -> bool {
    true
}

fn sorted(groups: &[libc::pid_t]) -> Vec<libc::pid_t> {
    let mut groups = groups.to_vec();
    groups.sort_unstable();
    groups
}

#[test]
fn register_is_idempotent_and_release_removes() {
    let mut registry = Registry::new();
    registry.apply(encode(REGISTER, 4242), alive);
    registry.apply(encode(REGISTER, 4242), alive);
    registry.apply(encode(REGISTER, 4343), alive);
    assert_eq!(sorted(registry.groups()), vec![4242, 4343]);
    registry.apply(encode(RELEASE, 4242), alive);
    assert_eq!(registry.groups(), &[4343]);
    registry.apply(encode(RELEASE, 4242), alive);
    assert_eq!(registry.groups(), &[4343]);
}

#[test]
fn records_never_target_init_or_every_process() {
    let mut registry = Registry::new();
    for group in [0, 1, -1, -4242] {
        registry.apply(encode(REGISTER, group), alive);
    }
    registry.apply(encode(b'X', 4242), alive);
    assert_eq!(registry.groups(), &[] as &[libc::pid_t]);
}

#[test]
fn prune_forgets_only_groups_that_are_gone() {
    let mut registry = Registry::new();
    for group in [10, 11, 12, 13] {
        registry.apply(encode(REGISTER, group), alive);
    }
    registry.prune(|group| group % 2 == 0);
    assert_eq!(sorted(registry.groups()), vec![10, 12]);
}

#[test]
fn a_full_table_prunes_before_it_refuses_a_group() {
    let mut registry = Registry::new();
    for group in 0..GROUP_CAPACITY as libc::pid_t {
        registry.apply(encode(REGISTER, group + 2), alive);
    }
    registry.apply(encode(REGISTER, 999_999), alive);
    assert!(!registry.groups().contains(&999_999));
    registry.apply(encode(REGISTER, 999_999), |group| group != 2);
    assert_eq!(registry.groups().len(), GROUP_CAPACITY);
    assert!(registry.groups().contains(&999_999));
    assert!(!registry.groups().contains(&2));
}

fn entry(pid: libc::pid_t, parent: libc::pid_t, group: libc::pid_t) -> ProcessEntry {
    ProcessEntry { pid, parent, group }
}

#[test]
fn the_tree_reaches_descendants_that_left_the_group() {
    // 100 leads the registered group; 102 moved to a group of its own (`timeout`), 103 is its
    // child, 104 left by `setsid` from 103. 200 and its child 201 belong to nobody registered,
    // and 1 (init) adopted 300, a process of the group's that daemonised before.
    let processes = [
        entry(1, 0, 1),
        entry(100, 50, 100),
        entry(101, 100, 100),
        entry(102, 101, 102),
        entry(103, 102, 102),
        entry(104, 103, 104),
        entry(200, 1, 200),
        entry(201, 200, 200),
        entry(300, 1, 300),
    ];
    let mut reached = [false; 9];
    mark_tree(&processes, &[100], &mut reached);
    let marked: Vec<libc::pid_t> = processes
        .iter()
        .zip(reached)
        .filter(|(_, reached)| *reached)
        .map(|(process, _)| process.pid)
        .collect();
    assert_eq!(marked, vec![100, 101, 102, 103, 104]);
}

#[test]
fn a_stat_line_is_read_after_the_last_parenthesis() {
    assert_eq!(
        parse_stat(b"4242 (a (weird) name) S 17 4242 4242 0 -1 4194560"),
        Some((17, 4242))
    );
    assert_eq!(parse_stat(b"4242 (sleep) S"), None);
    assert_eq!(parse_pid(b"12a"), None);
    assert_eq!(parse_pid(b"99999999999"), None);
    assert_eq!(parse_pid(b"31337"), Some(31337));
}
