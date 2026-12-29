#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu
# SPDX-License-Identifier: Apache-2.0
"""Draws how far ClawCod NTR is compatible with Claude Code, from docs/claude-compat.md.

Counts the rows of the four chapters of that file and writes:

- .github/compat-progress.svg (and -zh.svg, with Chinese labels) shows the implemented,
  partially implemented and unimplemented entries. Two muted segments stand outside the
  percentages: the entries "Deferred to jjcn" and, in grey, the ones "Not planned".
- The block between `<!-- compat-progress -->` and `<!-- /compat-progress -->` of README.md and
  README/README_CN.md: the bar and a line with the numbers.

Run it from anywhere after changing docs/claude-compat.md:

    python3 scripts/compat-progress.py          # rewrite the SVG and the README blocks
    python3 scripts/compat-progress.py --check  # exit 1 when they are out of date
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOC = ROOT / "docs" / "claude-compat.md"
# The program the READMEs describe: the command codex-cli builds (ccn here, jjcn in Jumbo Jet).
PROGRAM = tomllib.loads((ROOT / "codex-rs" / "cli" / "Cargo.toml").read_text(encoding="utf-8"))["bin"][0]["name"]
SVGS = {
    "en": ROOT / ".github" / "compat-progress.svg",
    "zh": ROOT / ".github" / "compat-progress-zh.svg",
}
# README -> (the bar's image, the compatibility document, language), as paths from the README.
READMES = {
    ROOT / "README.md": ("./.github/compat-progress.svg", "./docs/claude-compat.md", "en"),
    ROOT / "README" / "README_CN.md": ("../.github/compat-progress-zh.svg", "../docs/claude-compat.md", "zh"),
}

# Chapter heading prefix -> kind.
CHAPTERS = {
    "Fully compatible": "full",
    "Differences from Claude Code": "partial",
    "Not yet implemented": "todo",
    "Deferred to jjcn": "jjcn",
    "Not planned": "never",
}
# Each kind has a tinted fill and darker text. The pairs are (fill, text) for
# the light theme and then for the dark theme.
COLORS = {
    "full": (("#DCFCE7", "#166534"), ("#14301F", "#86EFAC")),
    "partial": (("#FEF3C7", "#92400E"), ("#33280E", "#FCD34D")),
    "todo": (("#DBEAFE", "#1E40AF"), ("#172A46", "#93C5FD")),
    "jjcn": (("#CFC8DE", "#3F3456"), ("#2E2A3A", "#C9BEE3")),
    "never": (("#E5E7EB", None), ("#262B33", None)),
}
# Kinds that count toward the percentages; the others are drawn but not counted.
COUNTED = ("full", "partial", "todo")
LABELS = {
    "en": {
        "full": "Fully compatible",
        "partial": "Partly compatible",
        "todo": "Unimplemented",
        "jjcn": "Deferred to jjcn",
        "never": "Not planned",
    },
    "zh": {"full": "完全兼容", "partial": "部分兼容", "todo": "尚未实现", "jjcn": "交给 jjcn", "never": "不做"},
}
SEPARATOR = re.compile(r"^\|\s*:?-{3,}")


def count_rows(text: str) -> dict[str, int]:
    """Table rows of each kind; a table's header row (the one above `| --- |`) is not counted."""
    counts = dict.fromkeys(COLORS, 0)
    kind = None
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if line.startswith("## "):
            title = line[3:].strip()
            kind = next((k for prefix, k in CHAPTERS.items() if title.startswith(prefix)), None)
            continue
        if kind is None or not line.startswith("|") or SEPARATOR.match(line):
            continue
        if i + 1 < len(lines) and SEPARATOR.match(lines[i + 1]):
            continue
        counts[kind] += 1
    return counts


def shares(counts: dict[str, int]) -> dict[str, float]:
    """Percent of the counted entries, summing to 100."""
    tracked = sum(counts[kind] for kind in COUNTED)
    full = round(100 * counts["full"] / tracked, 1)
    partial = round(100 * counts["partial"] / tracked, 1)
    return {"full": full, "partial": partial, "todo": round(100 - full - partial, 1)}


def svg(counts: dict[str, int], percent: dict[str, float], language: str) -> str:
    width, height, gap = 800, 36, 3
    total = sum(counts.values())
    kinds = [kind for kind in COLORS if counts[kind]]
    parts, x = [], 0.0
    for n, kind in enumerate(kinds):
        w = width * counts[kind] / total - (gap if n < len(kinds) - 1 else 0)
        parts.append(f'<rect class="{kind}" x="{x:.2f}" y="0" width="{max(w, 0):.2f}" height="{height}"/>')
        if COLORS[kind][0][1] and w >= 150:
            if kind in COUNTED:
                share, gap_attr = f'<tspan class="share">{percent[kind]:.1f}%</tspan>', ' dx="8"'
            else:
                share, gap_attr = "", ""
            parts.append(
                f'<text class="t-{kind}" x="{x + 16:.2f}" y="{height / 2 + 4.5:.1f}">{share}'
                f'<tspan class="name"{gap_attr}>{LABELS[language][kind]}</tspan></text>'
            )
        x += w + gap
    label = alt_text(counts, percent, "en")

    def theme(which: int, indent: str) -> str:
        rules = []
        for kind, colors in COLORS.items():
            fill, ink = colors[which]
            rules.append(f"{indent}.{kind} {{ fill: {fill}; }}")
            if ink:
                rules.append(f"{indent}.t-{kind} {{ fill: {ink}; }}")
        return "\n".join(rules)

    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!-- SPDX-FileCopyrightText: 2026 Tianyu (Sky) Lu -->
<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Generated by scripts/compat-progress.py from docs/claude-compat.md; do not edit. -->
<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-label="{label}">
  <title>{label}</title>
  <style>
    text {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Inter", "Noto Sans", Helvetica, Arial, "PingFang SC", "Microsoft YaHei", "Noto Sans CJK SC", sans-serif; font-size: 13px; }}
    .share {{ font-weight: 700; font-variant-numeric: tabular-nums; }}
    .name {{ font-weight: 500; }}
{theme(0, "    ")}
    @media (prefers-color-scheme: dark) {{
{theme(1, "      ")}
    }}
  </style>
  <clipPath id="pill"><rect width="{width}" height="{height}" rx="{height / 2}"/></clipPath>
  <g clip-path="url(#pill)">
  {"".join(parts)}
  </g>
</svg>
"""


def alt_text(counts: dict[str, int], percent: dict[str, float], language: str) -> str:
    if language == "zh":
        shares_ = [f"{LABELS['zh'][kind]} {percent[kind]:.1f}%" for kind in COUNTED if counts[kind]]
        return "Claude Code 兼容度：" + "，".join(shares_)
    names = {"full": "fully compatible", "partial": "partly", "todo": "unimplemented"}
    shares_ = [f"{percent[kind]:.1f}% {names[kind]}" for kind in COUNTED if counts[kind]]
    return "Claude Code compatibility: " + ", ".join(shares_)


def block(counts: dict[str, int], percent: dict[str, float], image: str, doc: str, language: str) -> str:
    tracked = sum(counts[kind] for kind in COUNTED)
    alt = alt_text(counts, percent, language)
    if language == "zh":
        notes = {"full": "", "partial": "，差异逐条写明", "todo": ""}
        counted = "，".join(
            f"{LABELS['zh'][kind]} **{percent[kind]:.1f}%**（{counts[kind]} 项{notes[kind]}）"
            for kind in COUNTED
            if counts[kind]
        )
        apart = [
            f"{counts[kind]} 项{'交给 jjcn' if kind == 'jjcn' else '不做'}" for kind in ("jjcn", "never") if counts[kind]
        ]
        line = f"{PROGRAM} 兼容度按清单中的 {tracked} 项统计。{counted}。"
        if apart:
            line += f"另有 {'、'.join(apart)}，{'都' if len(apart) > 1 else ''}不计入比例。"
        line += f"每项的分工和目标见 [Claude Code 兼容性]({doc})。"
    else:
        names = {"full": "fully compatible", "partial": "partly compatible", "todo": "unimplemented"}
        counted = [f"**{percent[kind]:.1f}%** {names[kind]} ({counts[kind]})" for kind in COUNTED if counts[kind]]
        counted = ", ".join(counted[:-1]) + (" and " if len(counted) > 1 else "") + counted[-1]
        apart = [
            f"{counts[kind]} {'are deferred to jjcn' if kind == 'jjcn' else 'are not planned'}"
            for kind in ("jjcn", "never")
            if counts[kind]
        ]
        line = f"The {PROGRAM} compatibility figures cover {tracked} entries: {counted}."
        if apart:
            line += f" Another {' and '.join(apart)}; they do not count toward the figures."
        line += f" [Claude Code compatibility]({doc}) gives the scope and target of each entry."
    return (
        "<!-- compat-progress -->\n"
        "<!-- Generated by scripts/compat-progress.py from docs/claude-compat.md; do not edit. -->\n"
        f'<p><img src="{image}" alt="{alt}" width="100%"></p>\n\n'
        f"{line}\n"
        "<!-- /compat-progress -->"
    )


BLOCK = re.compile(r"<!-- compat-progress -->.*?<!-- /compat-progress -->", re.S)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--check", action="store_true", help="exit 1 when the outputs are out of date")
    args = parser.parse_args()

    counts = count_rows(DOC.read_text(encoding="utf-8"))
    percent = shares(counts)
    wanted = {path: svg(counts, percent, language) for language, path in SVGS.items()}
    for path, (image, doc, language) in READMES.items():
        text = path.read_text(encoding="utf-8")
        if not BLOCK.search(text):
            print(f"{path.relative_to(ROOT)}: no `<!-- compat-progress -->` block", file=sys.stderr)
            return 2
        wanted[path] = BLOCK.sub(lambda _: block(counts, percent, image, doc, language), text, count=1)

    stale = [path for path, text in wanted.items() if not path.exists() or path.read_text(encoding="utf-8") != text]
    if args.check:
        for path in stale:
            print(f"out of date: `{path.relative_to(ROOT)}`", file=sys.stderr)
        return 1 if stale else 0
    for path in stale:
        path.write_text(wanted[path], encoding="utf-8")
    print(
        f"full {counts['full']} ({percent['full']}%), partial {counts['partial']} ({percent['partial']}%), "
        f"unimplemented {counts['todo']} ({percent['todo']}%), deferred to jjcn {counts['jjcn']}, "
        f"not planned {counts['never']}. updated {len(stale)} file(s)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
