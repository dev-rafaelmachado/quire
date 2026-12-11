#!/usr/bin/env python3
"""Count how spec folders write task notes, blockers and status (A1a, v0.4).

Reads only the folders given on the command line and prints counts per category
and per rule. It never prints a path, a file name, a title or a note: the output
is safe to paste into a public document. Python 3.9+, standard library only.

    python3 -I scripts/state-inventory.py <folder> [<folder> ...]

Each folder is searched for `tasks.md` and `summary.md`. A folder that cannot be
read marks the coverage as partial.
"""

from __future__ import annotations

import os
import re
import sys
import unicodedata
from collections import Counter

# A short or full commit hash, optionally after a repository name ("repo a1b2c3d").
HASH = r"[0-9a-f]{7,40}"
HASH_ITEM = re.compile(rf"^(?:\S+\s+){{0,3}}?\S*?{HASH}$")
TASK = re.compile(r"^\s*- \[([ xX])\] (?:T\d+\b.*?)?(.*)$")
TRAILING = re.compile(r"\(([^()]*)\)\s*$")
FIELD = re.compile(r"^\s*(?:- )?\*\*([^*]+?):?\*\*:?\s*(.*)$")

# Category rules, in precedence order. The first rule that matches a note wins.
# Patterns are matched on lower-case text without accents.
NOTE_RULES: list[tuple[str, str, re.Pattern[str]]] = [
    ("blocked", "bloqueado", re.compile(r"\b(bloquead[oa]s?|blocked|impedid[oa])\b")),
    ("review", "revisao", re.compile(r"\b(aguardando|awaiting|pendente|pending)\b[^;]*\b(revisao|review|aprovacao|approval)\b")),
    ("review", "teste-manual", re.compile(r"\b(aguardando|awaiting)\b[^;]*\b(teste|test|e2e|roteiro)\b[^;]*\b(manual|a mao|by hand)\b|\b(a mao|by hand)\b")),
    ("review", "aguardando-autor", re.compile(r"\b(aguardando|awaiting)\b[^;]*\b(autor|author|dev|usuario|user)\b")),
    ("review", "aguardando-teste", re.compile(r"\b(aguardando|awaiting)\s+(o\s+)?teste\b")),
    ("ci", "aguardando-ci", re.compile(r"\b(aguardando|awaiting|falta)\b[^;]*\b(ci|pipeline|tag|release|build)\b")),
    ("unverified", "testes-nao-rodados", re.compile(r"\b(testes?|tests?|validacao|validation)\b[^;]*\b(nao|not)\s+(executad|rodad|run|verificad)")),
    ("unverified", "fechamento-pendente", re.compile(r"\b(fechamento|closing|validacao|validation)\s+(pendente|pending)\b")),
]

NONE_WORDS = r"(nenhum|nenhuma|none|nada|sem bloqueios?|no blockers?|n/a|-|—)"
BLOCKER_NONE = re.compile(rf"^{NONE_WORDS}\.?$")
BLOCKER_NONE_QUALIFIED = re.compile(rf"^{NONE_WORDS}\s*([.;,:]|\s(para|no|na|nos|for|in)\b)")

STATUS_RULES: list[tuple[str, str, re.Pattern[str]]] = [
    ("blocked", "agente-parou", re.compile(r"\b(agente-parou|bloquead[oa]|blocked)\b")),
    ("review", "revisao", re.compile(r"\b(revisao|review|aguardando teste|awaiting test|agente-concluiu)\b")),
    ("done", "concluido", re.compile(r"\b(concluid[oa]s?|verified|verificad[oa]s?|publicad[oa]|done|aprovad[oa]|revisad[oa] pel[oa])\b")),
    ("in-progress", "em-andamento", re.compile(r"\b(em andamento|em execucao|in progress|implementando|publicando)\b")),
    ("paused", "pausado", re.compile(r"\b(pausad[oa]|paused)\b")),
]


def fold(text: str) -> str:
    """Lower case without accents, so rules match `revisão` and `Revisao` alike."""
    decomposed = unicodedata.normalize("NFKD", text.lower())
    return "".join(c for c in decomposed if not unicodedata.combining(c))


def split_note(line: str) -> tuple[bool, list[str]]:
    """Return whether the task has hashes and the free-text notes after them.

    Trailing groups in parentheses are read left to right. Inside a group, `;`
    separates segments; a segment whose comma items all end in a hash (with an
    optional label, as in `repo a1b2c3d` or `fix a1b2c3d`) lists commits, any
    other segment is a note. A group before the first hash belongs to the title.
    """
    rest, groups = line, []
    while (m := TRAILING.search(rest)) is not None:
        groups.insert(0, m.group(1))
        rest = rest[: m.start()].rstrip()
    has_hash, notes = False, []
    for group in groups:
        segments = [s.strip() for s in group.split(";") if s.strip()]
        hashes = [s for s in segments if all(HASH_ITEM.match(i.strip()) for i in s.split(",") if i.strip())]
        if not hashes and not has_hash:
            continue
        has_hash = has_hash or bool(hashes)
        notes.extend(s for s in segments if s not in hashes)
    return has_hash, notes


def classify(text: str, rules: list[tuple[str, str, re.Pattern[str]]]) -> tuple[str, str]:
    folded = fold(text)
    for category, rule, pattern in rules:
        if pattern.search(folded):
            return category, rule
    return "other", "-"


def main(folders: list[str]) -> int:
    if not folders:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    counts: dict[str, Counter[str]] = {
        "coverage": Counter(), "tasks": Counter(), "task-note": Counter(),
        "task-note-rule": Counter(), "blockers": Counter(), "status": Counter(),
        "status-rule": Counter(), "notes-per-task": Counter(),
    }
    for folder in folders:
        if not os.path.isdir(folder) or not os.access(folder, os.R_OK):
            counts["coverage"]["folders unreadable"] += 1
            continue
        counts["coverage"]["folders read"] += 1
        for root, _dirs, files in os.walk(folder, onerror=lambda _e: counts["coverage"].update(["dirs unreadable"])):
            for name in ("tasks.md", "summary.md"):
                if name not in files:
                    continue
                path = os.path.join(root, name)
                try:
                    with open(path, encoding="utf-8") as fh:
                        lines = fh.read().splitlines()
                except (OSError, UnicodeDecodeError):
                    counts["coverage"][f"{name} unreadable"] += 1
                    continue
                counts["coverage"][f"{name} read"] += 1
                if name == "tasks.md":
                    scan_tasks(lines, counts)
                else:
                    scan_summary(lines, counts)
    for section, counter in counts.items():
        print(f"[{section}]")
        for key, value in sorted(counter.items(), key=lambda kv: (-kv[1], kv[0])):
            print(f"  {key}: {value}")
    return 0


def scan_tasks(lines: list[str], counts: dict[str, Counter[str]]) -> None:
    for line in lines:
        m = TASK.match(line)
        if not m:
            continue
        state = "done" if m.group(1) in "xX" else "pending"
        has_hash, notes = split_note(line)
        counts["tasks"][f"{state}, {'with' if has_hash else 'no'} hash"] += 1
        counts["notes-per-task"][str(len(notes))] += 1
        best: tuple[int, str, str] | None = None
        order = ["blocked", "review", "ci", "unverified", "other"]
        for note in notes:
            category, rule = classify(note, NOTE_RULES)
            counts["task-note-rule"][f"{category}/{rule}"] += 1
            rank = order.index(category)
            if best is None or rank < best[0]:
                best = (rank, category, rule)
        counts["task-note"][f"{state}: {best[1] if best else 'no note'}"] += 1


def scan_summary(lines: list[str], counts: dict[str, Counter[str]]) -> None:
    seen_blocker = False
    for line in lines:
        m = FIELD.match(line)
        if not m:
            continue
        key, value = fold(m.group(1).strip()), m.group(2).strip()
        if key in ("bloqueios", "blockers") and not seen_blocker:
            seen_blocker = True
            folded = fold(value)
            if not folded:
                counts["blockers"]["empty (no blocker)"] += 1
            elif BLOCKER_NONE.match(folded):
                counts["blockers"]["none word"] += 1
            elif BLOCKER_NONE_QUALIFIED.match(folded):
                counts["blockers"]["none word + note"] += 1
            else:
                counts["blockers"]["text (blocker)"] += 1
        elif key == "status" and not line.lstrip().startswith("-"):
            category, rule = classify(value.split("·")[0], STATUS_RULES)
            counts["status"][category] += 1
            counts["status-rule"][f"{category}/{rule}"] += 1
    if not seen_blocker:
        counts["blockers"]["field absent (unknown)"] += 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
