"""Measures `paternity when` on ports that say which version they follow.

    python3 bench/versions.py [PATERNITY] [FOLDER]

Fetches the projects from GitHub, so it needs a network and a few minutes. FOLDER keeps the answers.
"""
import json, os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

here = os.path.dirname(os.path.abspath(__file__))
program = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "../target/release/paternity")
keep = sys.argv[2] if len(sys.argv) > 2 else None


def plain(tag):
    return tag.removeprefix("v")


def run(row):
    rewrite, original, stated, _ = row
    file = os.path.join(keep, rewrite.replace("/", "_") + ".json") if keep else None
    if file and os.path.exists(file):
        return json.load(open(file))
    done = subprocess.run([program, "when", rewrite, original, "--json"], capture_output=True, text=True)
    if done.returncode != 0:
        return {"error": done.stderr.strip()}
    if file:
        open(file, "w").write(done.stdout)
    return json.loads(done.stdout)


rows = [line.rstrip("\n").split("\t") for line in open(os.path.join(here, "versions.tsv")) if line[0] != "#"]
with ThreadPoolExecutor(4) as pool:
    answers = list(pool.map(run, rows))

exact = near = 0
for (rewrite, original, stated, _), answer in zip(rows, answers):
    if "error" in answer:
        print(f"{rewrite:42} {answer['error']}")
        continue
    best = [plain(tag) for tag in answer["best"]]
    number = lambda v: [int(n) for n in v.split(".")]
    inside = bool(best) and number(best[0]) <= number(stated) <= number(best[-1])
    # The same minor version: 16.8.1 for 16.8.2.
    close = inside or any(number(b)[:2] == number(stated)[:2] for b in best)
    exact, near = exact + inside, near + close
    found = "nothing" if not best else best[0] if len(best) == 1 else f"{best[0]} to {best[-1]}"
    verdict = "yes" if inside else "near" if close else "no"
    print(f"{rewrite:42} says {stated:8} found {found:20} {verdict:5} {len(answer['versions'])} of {answer['releases']} tried")
print(f"\n{exact} of {len(rows)} hold the stated version, and {near} are at least in the same minor version.")
