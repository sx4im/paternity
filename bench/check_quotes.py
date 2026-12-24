"""Checks the labels: every quote in the last column must be in the file it names.

usage: python3 -I bench/check_quotes.py PAIRS REPOS

A quote looks like  README.md: "exact words"  and is looked up in the second project of the row, then
in the first. White space does not matter. One row can have several, with a semicolon between them.
"""

import re
import sys
from pathlib import Path


def problem(name, words, projects, repos):
    """What is wrong with a quote, if anything."""
    paths = [Path(repos, p.split(":")[0].replace("/", "_"), name) for p in projects]
    paths = [p for p in paths if p.is_file() and not p.is_symlink()]
    texts = [" ".join(p.read_text(encoding="utf-8", errors="replace").split()) for p in paths]
    if not texts:
        return "no file " + name
    return None if any(words in t for t in texts) else "not in the file: " + words


def main(pairs, repos):
    checked, unquoted, bad = 0, 0, []
    for line in open(pairs, encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        # The lists with results have the score in the second column.
        kind, *_, a, b, why = line.rstrip("\n").split("\t")
        if kind not in ("port", "fork", "common"):
            continue
        if a.split(":")[0] == b.split(":")[0]:
            unquoted += 1
            continue
        quotes = re.findall(r'(\S+): "(.+?)"(?=; |$)', why)
        if not quotes:
            bad.append((a, b, "no quote"))
        for name, words in quotes:
            checked += 1
            if wrong := problem(name, " ".join(words.split()), (b, a), repos):
                bad.append((a, b, wrong))
    print(f"{checked} quotes checked, {unquoted} pairs inside one repository, {len(bad)} problems")
    for b in bad:
        print("  ", *b, sep="  ")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
