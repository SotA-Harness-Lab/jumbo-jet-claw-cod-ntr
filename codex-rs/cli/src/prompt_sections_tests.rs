// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use super::*;
use pretty_assertions::assert_eq;

const INSTRUCTIONS: &str = "# One\n\nFirst.\n\n## Inner\n\nSecond.\n\n# Two\n\nThird.\n";

#[test]
fn the_list_tells_what_became_of_each_section() {
    let overrides = InstructionOverrides::new(BTreeMap::from(
        ["one", "inner", "gone"].map(|id| (id.to_string(), "text".to_string())),
    ));
    assert_eq!(
        list(INSTRUCTIONS, &overrides),
        "id\tstate\theading\n\
         one\treplaced\t# One\n\
         inner\tin a replaced section\t## Inner\n\
         two\t-\t# Two\n\
         gone\tnot in this model's instructions\t\n"
    );
}

#[test]
fn a_section_is_printed_whole() {
    assert_eq!(
        text(INSTRUCTIONS, "one"),
        Some("# One\n\nFirst.\n\n## Inner\n\nSecond.")
    );
    assert_eq!(text(INSTRUCTIONS, "three"), None);
}
