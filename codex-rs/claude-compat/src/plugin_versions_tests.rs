// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::in_range;
use super::is_semantic;
use super::without_commit_suffix;

#[test]
fn a_version_is_checked_against_an_npm_range() {
    let cases = [
        ("~2.1.0", "2.1.4", true),
        ("~2.1.0", "2.2.0", false),
        ("^2.0", "2.9.1", true),
        ("^2.0", "3.0.0", false),
        (">=1.4", "1.4.0", true),
        (">=1.4", "1.3.9", false),
        ("=2.1.0", "2.1.0", true),
        ("=2.1.0", "2.1.1", false),
        (">=1.4 <2", "1.9.0", true),
        (">=1.4 <2", "2.0.0", false),
        ("^1.0 || ^3.0", "3.2.0", true),
        ("^1.0 || ^3.0", "2.0.0", false),
        ("^2.0", "v2.3.0", true),
        ("^2.0", "2.3.0+build.5", true),
        // A pre-release is inside no range that names none.
        ("^2.0", "2.1.0-beta.1", false),
    ];
    for (range, version, expected) in cases {
        assert_eq!(
            in_range(range, version),
            Some(expected),
            "{version} in {range:?}"
        );
    }
}

#[test]
fn a_version_that_is_not_semantic_is_in_no_range_and_a_bad_range_is_not_read() {
    assert_eq!(in_range("^2.0", "8713c5b"), Some(false));
    assert_eq!(in_range("^2.0", "unknown"), Some(false));
    assert_eq!(in_range("^2.0", "2.1"), Some(false));
    assert_eq!(in_range("latest", "2.0.0"), None);
    assert_eq!(in_range("latest", "unknown"), None);
    assert_eq!(in_range("^2.0.0-0", "2.0.0-beta.1"), None);
    assert!(is_semantic("2.0.0-beta.1"));
    assert!(!is_semantic("8713c5b11005"));
    assert!(!is_semantic("1.2.3.4"));
}

#[test]
fn the_commit_after_a_tag_resolved_version_is_left_out() {
    assert_eq!(without_commit_suffix("2.1.0-8713c5b11005"), "2.1.0");
    assert_eq!(without_commit_suffix("2.1.0"), "2.1.0");
    assert_eq!(without_commit_suffix("2.1.0-beta.1"), "2.1.0-beta.1");
    assert_eq!(without_commit_suffix("8713c5b11005"), "8713c5b11005");
    assert_eq!(
        without_commit_suffix("2.1.0-8713c5b1100g"),
        "2.1.0-8713c5b1100g"
    );
}
