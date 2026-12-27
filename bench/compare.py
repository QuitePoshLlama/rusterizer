#!/usr/bin/env python3
"""Compare A_r*.csv vs B_r*.csv produced by bench/ab.sh. Pure stdlib.

Usage: bench/compare.py RESULTS_DIR [--a-label NAME] [--b-label NAME]
See bench/README.md for how to read the output.
"""
import argparse, csv, glob, os, random, statistics as st

METRICS = ["transform_us", "triangle_us", "frame_us"]
SEGMENTS = ["orbit", "fly", "all"]


def load(path):
    """Rows of one run, without the warmup frames."""
    with open(path) as f:
        return [r for r in csv.DictReader(f) if r["segment"] != "warmup"]


def pct(xs, q):
    """The value that a fraction q of the frames stay at or below."""
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(q * len(xs)))]


def boot_ci(a, b, n=2000, seed=0):
    """95% bootstrap CI for (median(b) / median(a) - 1)."""
    rng = random.Random(seed)
    out = []
    for _ in range(n):
        ra = st.median(rng.choices(a, k=len(a)))
        rb = st.median(rng.choices(b, k=len(b)))
        out.append(rb / ra - 1)
    out.sort()
    return out[int(0.025 * n)], out[int(0.975 * n)]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("results")
    ap.add_argument("--a-label", default="A")
    ap.add_argument("--b-label", default="B")
    args = ap.parse_args()

    runs = {k: [load(p) for p in sorted(glob.glob(os.path.join(args.results, f"{k}_r*.csv")))] for k in "AB"}
    if not runs["A"] or not runs["B"]:
        raise SystemExit("no A_r*.csv / B_r*.csv files found")

    print(f"\nA = {args.a_label}   B = {args.b_label}   ({len(runs['A'])} vs {len(runs['B'])} runs)")
    print("Times in µs. Δ = B/A - 1 on the pooled medians, with a 95% bootstrap CI. Per-run medians show run-to-run noise.\n")
    for seg in SEGMENTS:
        pick = lambda rows: [r for r in rows if seg == "all" or r["segment"] == seg]
        tris = {k: st.mean(int(r["tris"]) for run in runs[k] for r in pick(run)) for k in "AB"}
        print(f"[{seg}]  mean triangles rasterized/frame: A {tris['A']:.0f}  B {tris['B']:.0f}")
        print(f"  {'metric':<13}{'A med':>9}{'B med':>9}{'Δ med':>9}{'95% CI':>18}{'A mean':>9}{'B mean':>9}{'Δ mean':>9}{'A p95':>9}{'B p95':>9}   per-run medians A | B")
        for m in METRICS:
            pooled = {k: [float(r[m]) for run in runs[k] for r in pick(run)] for k in "AB"}
            per_run = {k: [st.median(float(r[m]) for r in pick(run)) for run in runs[k]] for k in "AB"}
            ma, mb = st.median(pooled["A"]), st.median(pooled["B"])
            na, nb = st.mean(pooled["A"]), st.mean(pooled["B"])
            lo, hi = boot_ci(pooled["A"], pooled["B"])
            fmt = lambda xs: " ".join(f"{x:.0f}" for x in xs)
            print(f"  {m:<13}{ma:>9.0f}{mb:>9.0f}{mb / ma - 1:>+9.1%}   [{lo:+.1%}, {hi:+.1%}]"
                  f"{na:>9.0f}{nb:>9.0f}{nb / na - 1:>+9.1%}"
                  f"{pct(pooled['A'], .95):>9.0f}{pct(pooled['B'], .95):>9.0f}   {fmt(per_run['A'])} | {fmt(per_run['B'])}")
        print()


if __name__ == "__main__":
    main()
