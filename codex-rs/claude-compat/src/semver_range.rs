// SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
// SPDX-License-Identifier: Apache-2.0

//! npm's semver ranges (`https://github.com/npm/node-semver#ranges`), which a Claude Code
//! plugin's `engines["claude-code"]` is written in: `||` between alternatives, comparators
//! (`<`, `<=`, `>`, `>=`, `=`) separated by spaces, `~`, `^`, hyphen ranges (`1.2 - 2.3`) and
//! partial versions with `x`, `X` or `*`. Pre-release versions are not handled.

type Version = (u64, u64, u64);

/// One bound of a comparator: the version and whether it is included.
type Bound = (Version, bool);

/// Whether `version` is in `range`; `None` when the range cannot be read.
pub fn satisfies(version: Version, range: &str) -> Option<bool> {
    let mut any = false;
    for alternative in range.split("||") {
        if alternative_satisfied(version, alternative.trim())? {
            any = true;
        }
    }
    Some(any)
}

fn alternative_satisfied(version: Version, alternative: &str) -> Option<bool> {
    let parts = alternative.split_whitespace().collect::<Vec<_>>();
    let comparators = match parts.as_slice() {
        [low, "-", high] => vec![
            (Some((filled(partial(low)?), true)), None),
            (None, upper_of_partial(partial(high)?)),
        ],
        _ => {
            // `>= 1.2` is read as `>=1.2`.
            let mut joined = Vec::new();
            let mut pending = String::new();
            for part in parts {
                if part
                    .chars()
                    .all(|c| matches!(c, '<' | '>' | '=' | '~' | '^'))
                {
                    pending.push_str(part);
                } else {
                    joined.push(format!("{pending}{part}"));
                    pending.clear();
                }
            }
            if !pending.is_empty() {
                return None;
            }
            joined
                .iter()
                .map(|comparator| bounds(comparator))
                .collect::<Option<Vec<_>>>()?
        }
    };
    Some(comparators.iter().all(|(lower, upper)| {
        lower.is_none_or(|(bound, inclusive)| version > bound || (inclusive && version == bound))
            && upper
                .is_none_or(|(bound, inclusive)| version < bound || (inclusive && version == bound))
    }))
}

/// A version with the parts it names: `1.2` is `[1, 2]`, `*` and `1.x` stop at the wildcard.
fn partial(text: &str) -> Option<Vec<u64>> {
    let text = text.strip_prefix('v').unwrap_or(text);
    if text.is_empty() {
        return Some(Vec::new());
    }
    let mut parts = Vec::new();
    for part in text.split('.') {
        if matches!(part, "x" | "X" | "*") {
            break;
        }
        parts.push(part.parse().ok()?);
    }
    (parts.len() <= 3).then_some(parts)
}

fn filled(parts: Vec<u64>) -> Version {
    let part = |index: usize| parts.get(index).copied().unwrap_or(0);
    (part(0), part(1), part(2))
}

/// The version after the last one a partial version covers: `1.2` covers up to `1.3.0`.
fn next_after(parts: &[u64]) -> Option<Version> {
    match parts {
        [major] => Some((major + 1, 0, 0)),
        [major, minor] => Some((*major, minor + 1, 0)),
        _ => None,
    }
}

/// The upper bound of the versions a partial version covers.
fn upper_of_partial(parts: Vec<u64>) -> Option<Bound> {
    match parts.len() {
        0 => None,
        3 => Some((filled(parts), true)),
        _ => next_after(&parts).map(|next| (next, false)),
    }
}

fn bounds(comparator: &str) -> Option<(Option<Bound>, Option<Bound>)> {
    let (operator, rest) = ["<=", ">=", "<", ">", "=", "~", "^"]
        .iter()
        .find_map(|operator| {
            comparator
                .strip_prefix(operator)
                .map(|rest| (*operator, rest))
        })
        .unwrap_or(("", comparator));
    let parts = partial(rest)?;
    let full = parts.len() == 3;
    Some(match operator {
        "" | "=" => {
            if parts.is_empty() {
                (None, None)
            } else {
                (Some((filled(parts.clone()), true)), upper_of_partial(parts))
            }
        }
        ">=" => (Some((filled(parts), true)), None),
        "<" => (None, (!parts.is_empty()).then(|| (filled(parts), false))),
        ">" if full => (Some((filled(parts), false)), None),
        ">" if parts.is_empty() => (None, Some(((0, 0, 0), false))),
        ">" => (next_after(&parts).map(|next| (next, true)), None),
        "<=" => (None, upper_of_partial(parts)),
        "~" => {
            let upper = match parts.as_slice() {
                [] => None,
                [major] => Some((major + 1, 0, 0)),
                [major, minor, ..] => Some((*major, minor + 1, 0)),
            };
            (Some((filled(parts), true)), upper.map(|next| (next, false)))
        }
        "^" => {
            let upper = match parts.as_slice() {
                [] => None,
                [major, ..] if *major > 0 => Some((major + 1, 0, 0)),
                [_] => Some((1, 0, 0)),
                [_, minor, ..] if *minor > 0 => Some((0, minor + 1, 0)),
                [_, _] => Some((0, 1, 0)),
                [_, _, patch] => Some((0, 0, patch + 1)),
                _ => None,
            };
            (Some((filled(parts), true)), upper.map(|next| (next, false)))
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "semver_range_tests.rs"]
mod tests;
