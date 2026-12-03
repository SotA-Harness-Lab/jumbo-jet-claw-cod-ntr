// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;

use codex_utils_absolute_path::AbsolutePathBuf;
use pretty_assertions::assert_eq;

use super::carried_in;
use super::record_next;

fn absolute(path: &std::path::Path) -> AbsolutePathBuf {
    AbsolutePathBuf::from_absolute_path(path).expect("absolute path")
}

#[test]
fn each_environment_keeps_its_own_directory() {
    let first = tempfile::tempdir().expect("tempdir");
    let second = tempfile::tempdir().expect("tempdir");
    let first_project = absolute(first.path());
    let second_project = absolute(second.path());
    let first_sub = first.path().join("crates");
    let second_sub = second.path().join("docs");
    std::fs::create_dir(&first_sub).expect("create dir");
    std::fs::create_dir(&second_sub).expect("create dir");
    let mut carried = HashMap::new();

    // A `cd` in one environment leaves the other in its project.
    record_next(
        &mut carried,
        "first",
        &first_project,
        Some(absolute(&first_sub)),
    );
    assert_eq!(
        carried_in(&carried, "first", &first_project),
        Some(absolute(&first_sub))
    );
    assert_eq!(carried_in(&carried, "second", &second_project), None);

    // A `cd` in the other one does not replace the first one's.
    record_next(
        &mut carried,
        "second",
        &second_project,
        Some(absolute(&second_sub)),
    );
    assert_eq!(
        carried_in(&carried, "first", &first_project),
        Some(absolute(&first_sub))
    );
    assert_eq!(
        carried_in(&carried, "second", &second_project),
        Some(absolute(&second_sub))
    );

    // Going back to the project in one environment does not clear the other's.
    record_next(&mut carried, "first", &first_project, None);
    assert_eq!(carried_in(&carried, "first", &first_project), None);
    assert_eq!(
        carried_in(&carried, "second", &second_project),
        Some(absolute(&second_sub))
    );
}

#[test]
fn a_directory_is_not_carried_into_another_project_or_once_it_is_gone() {
    let project = tempfile::tempdir().expect("tempdir");
    let other = tempfile::tempdir().expect("tempdir");
    let project_dir = absolute(project.path());
    let sub = project.path().join("sub");
    std::fs::create_dir(&sub).expect("create dir");
    let mut carried = HashMap::new();
    record_next(&mut carried, "local", &project_dir, Some(absolute(&sub)));

    assert_eq!(carried_in(&carried, "local", &absolute(other.path())), None);
    std::fs::remove_dir(&sub).expect("remove dir");
    assert_eq!(carried_in(&carried, "local", &project_dir), None);
}
