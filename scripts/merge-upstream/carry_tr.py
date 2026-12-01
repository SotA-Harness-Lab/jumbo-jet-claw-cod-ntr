# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
"""Carries ccn's translation wrappers over to upstream's side before a merge.

ccn wraps the TUI's English text in tr!, one line at a time, and upstream keeps changing the lines
around it. Git takes a change of ccn's next to a change of upstream's for one conflict, so most of
the TUI's conflicts in a merge of upstream are a tr! line beside upstream's edit. When ccn changed a
line only to add tr! (one line for one, mostly the same text) and upstream left that line as it was,
the line is put into the common ancestor and into upstream's side as ccn has it, so the merge sees no
change of ccn's there. A line upstream changed itself stays a conflict: its new English needs a new
translation.
"""

from difflib import SequenceMatcher

TRANSLATED = "tr!"
MIN_SIMILARITY = 0.5


def _is_wrap(base_line, ours_line):
    if TRANSLATED not in ours_line or TRANSLATED in base_line:
        return False
    return SequenceMatcher(None, base_line, ours_line, autojunk=False).ratio() >= MIN_SIMILARITY


def carry_wraps(base, ours, theirs):
    """Takes the three sides as lists of lines and returns the ancestor and upstream's side with
    ccn's wraps carried over, and each carried wrap as (line in the ancestor, before, after)."""
    wraps = {}
    for tag, i1, i2, j1, j2 in SequenceMatcher(None, base, ours, autojunk=False).get_opcodes():
        if tag != "replace" or i2 - i1 != j2 - j1:
            continue
        for offset in range(i2 - i1):
            if _is_wrap(base[i1 + offset], ours[j1 + offset]):
                wraps[i1 + offset] = ours[j1 + offset]
    if not wraps:
        return base, theirs, []
    new_base, new_theirs, carried = list(base), list(theirs), []
    for tag, i1, i2, j1, _ in SequenceMatcher(None, base, theirs, autojunk=False).get_opcodes():
        if tag != "equal":
            continue
        for offset in range(i2 - i1):
            line = wraps.get(i1 + offset)
            if line is not None:
                new_base[i1 + offset] = line
                new_theirs[j1 + offset] = line
                carried.append((i1 + offset + 1, base[i1 + offset], line))
    return new_base, new_theirs, carried
