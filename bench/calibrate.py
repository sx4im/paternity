"""Fits the score to projects whose history is known. Needs numpy and scipy.

usage: python3 bench/calibrate.py COUNTS [--write]

COUNTS is what `cargo run --release --example bench` prints. With --write, the result goes to
src/calibration.rs and bench/results.tsv.

For each kind of evidence we ask how likely the count is for a port, and how likely it is for
an independent project. The answers are beta-binomial distributions, one for each group. Their
ratio is what geneticists call the paternity index. The logs of the ratios are added up, and one
slope turns the sum into a probability, because the kinds of evidence are not independent.

Every pair is judged by a fit that has seen neither of its two projects.
"""
import math, multiprocessing, os, sys
import numpy as np
from scipy.optimize import minimize, minimize_scalar
from scipy.special import betaln, gammaln

LOCI = ["Names", "Functions", "Messages", "Comments", "Flow", "Twins", "Order"]
# Markers of one project are not independent draws, so a large count is worth 200 at most.
MOST = 200
# The share of projects that we expect to behave in a way we have not seen yet.
SURPRISE = 0.02
# The share of ports in which a kind of evidence is lost entirely: every comment rewritten, every name changed.
# Then the count looks like that of an independent project. The log loss is flat from 0.1 to 0.3.
LOST = 0.1
PORT, OTHER = ("port", "fork"), ("independent", "api")


def read(path):
    rows = []
    for line in open(path):
        cells = line.rstrip("\n").split("\t")
        row = {"kind": cells[0], "names": cells[1:3], "repos": {c.split(":")[0] for c in cells[1:3]}, "all": {}}
        for cell in cells[3:]:
            name, value = cell.split("=")
            row["all"][name] = [int(x) for x in value.split(":")[0].split("/")]
            shared, of = map(int, value.split(":")[1].split("/"))
            scale = max(1.0, of / MOST)
            row[name] = (shared / scale, of / scale)
        rows.append(row)
    return rows


def logpdf(k, n, a, b):
    inside = gammaln(n + 1) - gammaln(k + 1) - gammaln(n - k + 1) + betaln(k + a, n - k + b) - betaln(a, b)
    return np.logaddexp(math.log(1 - SURPRISE) + inside, math.log(SURPRISE) - np.log(n + 1))


def portpdf(k, n, port, other):
    return np.logaddexp(math.log(1 - LOST) + logpdf(k, n, *port), math.log(LOST) + logpdf(k, n, *other))


def fit_group(rows, locus, other=None):
    counts = np.array([r[locus] for r in rows if r[locus][1] > 0], float)
    if len(counts) < 4:
        return None
    k, n = counts.T
    pdf = (lambda p: logpdf(k, n, *p)) if other is None else (lambda p: portpdf(k, n, p, other))
    loss = lambda p: -pdf(np.exp(p)).sum() + 0.02 * (p**2).sum()
    return np.exp(min((minimize(loss, x, method="Nelder-Mead") for x in ([0, 2], [0, 0], [-1, 1])), key=lambda r: r.fun).x)


def fit(rows):
    ports, others = [r for r in rows if r["kind"] in PORT], [r for r in rows if r["kind"] in OTHER]
    model = {}
    for locus in LOCI:
        other = fit_group(others, locus)
        model[locus] = (fit_group(ports, locus, other), other)
    return model


def index(row, model, locus):
    """Log10 of how much likelier the count is for a port."""
    k, n = row[locus]
    port, other = model[locus]
    if n == 0 or port is None or other is None:
        return 0.0
    # The ratio can dip near the ends. Sharing more must never count for less.
    k = np.append(np.arange(0, math.floor(k) + 1), k)
    return float((portpdf(k, n, port, other) - logpdf(k, n, *other)).max()) / math.log(10)


def judge(job):
    row, rows = job
    unseen = fit([x for x in rows if not row["repos"] & x["repos"]])
    return [index(row, unseen, locus) for locus in LOCI]


def usual(rows, locus):
    """The shared part in the middle 80% of these pairs, in percent."""
    parts = [100 * r["all"][locus][0] / r["all"][locus][1] for r in rows if r["all"][locus][1] >= 5]
    return [round(float(x), 1) for x in np.quantile(parts, (0.1, 0.9))] if parts else [0.0, 0.0]


def shown(score):
    return min(99, max(1, round(score)))


def main():
    rows = read(sys.argv[1])
    model = fit(rows)
    with multiprocessing.Pool(4) as pool:
        for r, x in zip(rows, pool.map(judge, [(r, rows) for r in rows])):
            r["index"], r["sum"] = x, sum(x)
    known = [(r["sum"], 1 if r["kind"] in PORT else -1) for r in rows if r["kind"] in PORT + OTHER]
    slope = minimize_scalar(lambda s: sum(math.log1p(math.exp(-y * s * x)) for x, y in known), bounds=(0.1, 2.3), method="bounded").x
    for r in rows:
        r["score"] = 100 / (1 + math.exp(-slope * r["sum"]))
    ports, others = [[r["score"] for r in rows if r["kind"] in g] for g in (PORT, OTHER)]
    better = sum((p > o) + 0.5 * (p == o) for p in ports for o in others) / len(ports) / len(others)
    loss = sum(math.log2(1 + math.exp(-y * slope * x)) for x, y in known)
    print(f"slope {slope:.3f}, log loss {loss:.1f} bits, area under the curve {better:.4f}")
    for low, high in ((20, 80), (50, 50)):
        print(f"ports at {high} or more: {sum(p >= high for p in ports)} of {len(ports)}. "
              f"Independent at {high} or more: {sum(o >= high for o in others)}, under {low}: {sum(o < low for o in others)} of {len(others)}")
    order = {"port": 0, "fork": 0, "sibling": 1, "unsure": 2, "api": 3, "independent": 4}
    rows.sort(key=lambda r: (order[r["kind"]], -r["score"]))
    if "-v" in sys.argv:
        for r in rows:
            print(f"{r['kind']:12}{r['score']:6.1f}  {r['names'][0]:44}{r['names'][1]:42}" + " ".join(f"{x:5.1f}" for x in r["index"]))
    if "--write" in sys.argv:
        root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        numbers = lambda p: f"[{p[0]:.4f}, {p[1]:.4f}]"
        with open(os.path.join(root, "src/calibration.rs"), "w") as f:
            f.write("//! Written by `bench/calibrate.py` from the pairs in `bench/pairs.tsv`. Do not edit.\n#![allow(clippy::approx_constant)]\n\nuse crate::compare::Locus;\n\n")
            f.write("/// For each kind of evidence, the beta distribution of the shared part in ports and in independent projects.\n")
            f.write(f"pub const LOCI: [(Locus, [f64; 2], [f64; 2]); {len(LOCI)}] = [\n")
            for locus in LOCI:
                f.write(f"    (Locus::{locus}, {numbers(model[locus][0])}, {numbers(model[locus][1])}),\n")
            f.write(f"];\n\n/// Turns the sum of the logs into a score.\npub const SLOPE: f64 = {slope:.4f};\n")
            groups = [[r for r in rows if r["kind"] in g] for g in (PORT, OTHER)]
            f.write(f"\n/// What the middle 80% of ports and of independent projects share, in percent.\npub const USUAL: [(Locus, [f32; 2], [f32; 2]); {len(LOCI)}] = [\n")
            for locus in LOCI:
                f.write(f"    (Locus::{locus}, {usual(groups[0], locus)}, {usual(groups[1], locus)}),\n")
            f.write("];\n")
            for name, what, group in (("PORTS", "known ports", groups[0]), ("OTHERS", "independent projects that do the same job", groups[1])):
                scores = sorted(shown(r["score"]) for r in group)
                f.write(f"\n/// Scores of {what}. No score comes from a fit that has seen the project.\npub const {name}: [u8; {len(scores)}] = {scores};\n")
            # The same numbers as the constants above, or the check would fail on rounding.
            rounded = {x: tuple(np.round(p, 4) for p in model[x]) for x in LOCI}
            counts = [(0, 1), (1, 1), (3, 17), (0, 90), (60, 150), (700, 2100), (5, 4000)]
            f.write(f"\n/// Some results of the script, to check the Rust version with.\n#[cfg(test)]\npub const CHECKS: [(Locus, u32, u32, f64); {len(LOCI) * len(counts)}] = [\n")
            for locus in LOCI:
                for k, n in counts:
                    scale = max(1.0, n / MOST)
                    f.write(f"    (Locus::{locus}, {k}, {n}, {index({locus: (k / scale, n / scale)}, rounded, locus):.5f}),\n")
            f.write("];\n")
        with open(os.path.join(root, "bench/results.tsv"), "w") as f:
            f.write("# Each pair scored by a fit that has seen neither project.\n# kind\tscore\toriginal\trewrite\t" + "\t".join(LOCI) + "\n")
            for r in rows:
                f.write(f"{r['kind']}\t{shown(r['score'])}\t{r['names'][0]}\t{r['names'][1]}\t" + "\t".join(f"{x:.1f}" for x in r["index"]) + "\n")


main()
