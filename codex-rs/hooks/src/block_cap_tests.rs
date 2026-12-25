// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::ffi::OsString;

use pretty_assertions::assert_eq;

use super::*;

#[test]
fn the_cap_is_eight_unless_the_variable_sets_a_whole_number() {
    assert_eq!(parse_stop_hook_block_cap(None), Some(8));
    assert_eq!(parse_stop_hook_block_cap(Some("20")), Some(20));
    assert_eq!(parse_stop_hook_block_cap(Some(" 3 ")), Some(3));
    assert_eq!(parse_stop_hook_block_cap(Some("")), Some(8));
    assert_eq!(parse_stop_hook_block_cap(Some("many")), Some(8));
    assert_eq!(parse_stop_hook_block_cap(Some("-1")), Some(8));
}

#[test]
fn zero_turns_the_cap_off() {
    assert_eq!(parse_stop_hook_block_cap(Some("0")), None);
}

#[test]
fn the_cap_is_read_from_a_runtimes_environment() {
    let environment: Vec<(OsString, OsString)> = vec![
        ("PATH".into(), "/usr/bin".into()),
        (STOP_HOOK_BLOCK_CAP_ENV.into(), "2".into()),
    ];
    assert_eq!(stop_hook_block_cap_in(&environment), Some(2));
    let unset: Vec<(OsString, OsString)> = vec![("PATH".into(), "/usr/bin".into())];
    assert_eq!(stop_hook_block_cap_in(&unset), Some(8));
}
