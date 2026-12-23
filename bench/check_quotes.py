"""Checks the labels: every quote in the last column must be in the file it names.

usage: python3 -I bench/check_quotes.py PAIRS REPOS

A quote looks like  README.md: "exact words"  and is looked up in the second project of the row,
or in the first if the second does not have the file. White space does not matter.
"""

import re
import sys
from pathlib import Path


def main(pairs, repos):
    checked, unquoted, bad = 0, 0, []
    for line in open(pairs, encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        kind, a, b, why = line.rstrip("\n").split("\t")
        if kind not in ("port", "fork"):
            continue
        if a.split(":")[0] == b.split(":")[0]:
            unquoted += 1
            continue
        found = re.fullmatch(r'(\S+): "(.+)"', why)
        if not found:
            bad.append((a, b, "no quote"))
            continue
        name, words = found[1], " ".join(found[2].split())
        for project in (b, a):
            path = Path(repos, project.split(":")[0].replace("/", "_"), name)
            if path.is_file() and not path.is_symlink():
                text = " ".join(path.read_text(encoding="utf-8", errors="replace").split())
                break
        else:
            bad.append((a, b, "no file " + name))
            continue
        if words not in text:
            bad.append((a, b, "not in the file: " + words))
        checked += 1
    print(f"{checked} quotes checked, {unquoted} pairs inside one repository, {len(bad)} problems")
    for b in bad:
        print("  ", *b, sep="  ")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
