// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use pretty_assertions::assert_eq;

use super::satisfies;

#[test]
fn npm_ranges_are_read_as_npm_reads_them() {
    let version = (2, 1, 330);
    let cases = [
        (">=2.1.400", Some(false)),
        (">=2.1.300", Some(true)),
        (">= 2.1.300", Some(true)),
        ("^2.1.0", Some(true)),
        ("^3", Some(false)),
        ("~2.1.0", Some(true)),
        ("~2.0", Some(false)),
        ("2.x", Some(true)),
        ("2.1", Some(true)),
        ("2.1.329", Some(false)),
        ("*", Some(true)),
        ("", Some(true)),
        ("<2.1.330", Some(false)),
        ("<=2.1", Some(true)),
        (">2.1", Some(false)),
        (">=2.0.0 <2.1.300", Some(false)),
        ("<2.0.0 || >=2.1.300", Some(true)),
        ("2.0.0 - 2.1", Some(true)),
        ("2.0.0 - 2.1.200", Some(false)),
        ("latest", None),
        (">=", None),
    ];
    let results = cases
        .iter()
        .map(|(range, _)| (*range, satisfies(version, range)))
        .collect::<Vec<_>>();
    assert_eq!(results, cases.to_vec());
}
