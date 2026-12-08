#!/usr/bin/env python3
"""usage:
  python experiments/scripts/plot_runtime_breakdown.py experiments/fig7_scalability/results
"""

import argparse
import glob
import json
import os
from collections import defaultdict

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

ASSIGN_COLOR = "#984ea3"
LACAM_COLOR = "#ff7f00"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("results", nargs="+")
    ap.add_argument("--solver", default="tact")
    ap.add_argument("--out-dir", default=None)
    ap.add_argument("--fontsize", type=float, default=11)
    args = ap.parse_args()

    out_dir = args.out_dir or os.path.join(
        os.path.dirname(os.path.abspath(args.results[0].rstrip("/"))), "figs"
    )

    assign = defaultdict(list)
    lacam = defaultdict(list)
    for d in args.results:
        for path in glob.glob(os.path.join(d, "*.json")):
            with open(path) as f:
                rec = json.load(f)
            if rec["config"]["solver"] != args.solver:
                continue
            if not rec["result"]["solved"]:
                continue
            n = rec["instance"]["num_agents"]
            assign[n].append(rec["result"]["assignment_ms_mean"])
            lacam[n].append(rec["result"]["lacam_ms_mean"])

    if not assign:
        raise SystemExit("no records found; run the experiment first")

    ns = sorted(assign)
    a_means = [np.mean(assign[n]) for n in ns]
    l_means = [np.mean(lacam[n]) for n in ns]

    plt.rcParams.update({"font.family": "serif", "font.size": args.fontsize})
    os.makedirs(out_dir, exist_ok=True)

    x = np.arange(len(ns))
    width = 0.38
    fig, ax = plt.subplots(figsize=(3.4, 2.6))
    bars_a = ax.bar(x - width / 2, a_means, width, color=ASSIGN_COLOR,
                    label="assignment")
    bars_l = ax.bar(x + width / 2, l_means, width, color=LACAM_COLOR,
                    label="LaCAM")
    for bars in (bars_a, bars_l):
        for b in bars:
            v = b.get_height()
            ax.annotate(f"{v:.1f}", (b.get_x() + b.get_width() / 2, v),
                        textcoords="offset points", xytext=(0, 2),
                        ha="center", fontsize=args.fontsize - 3)
    ax.set_yscale("log")
    ax.set_xticks(x)
    ax.set_xticklabels([f"{n // 1000}k" if n >= 1000 else str(n) for n in ns])
    ax.set_xlabel("agents", fontsize=args.fontsize)
    ax.set_ylabel("runtime [ms]", fontsize=args.fontsize)
    ax.legend(fontsize=args.fontsize - 2, frameon=False, loc="upper left")
    fig.tight_layout()
    out = os.path.join(out_dir, "runtime_breakdown.pdf")
    fig.savefig(out, bbox_inches="tight")
    plt.close(fig)
    print(f"wrote {out}")

    for n in ns:
        print(f"n={n}: assignment {np.mean(assign[n]):.2f} ms, "
              f"LaCAM {np.mean(lacam[n]):.1f} ms over {len(assign[n])} runs")


if __name__ == "__main__":
    main()
