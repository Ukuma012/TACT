#!/usr/bin/env python3
"""
usage:
  python experiments/scripts/plot_optimality.py experiments/fig4_optimality/results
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

SERIES = {
    ("ita-ecbs", 1.0): ("ITA-ECBS w=1.00", "#ff7f00", "v", "none", -0.27),
    ("ita-ecbs", 1.1): ("ITA-ECBS w=1.10", "#ff7f00", "v", "full", -0.09),
    ("tact", None): ("TACT", "#e8000b", "o", "full", 0.09),
    ("dbs-hungarian", None): ("D-H", "#1f4fff", "^", "full", 0.27),
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("results", nargs="+")
    ap.add_argument("--out-dir", default=None)
    ap.add_argument("--fontsize", type=float, default=11)
    args = ap.parse_args()

    out_dir = args.out_dir or os.path.join(
        os.path.dirname(os.path.abspath(args.results[0].rstrip("/"))), "figs"
    )

    values = defaultdict(list)
    lower_bound = {}
    map_base = None
    for d in args.results:
        for path in glob.glob(os.path.join(d, "*.json")):
            with open(path) as f:
                rec = json.load(f)
            solver = rec["config"]["solver"]
            scenario = rec["labels"].get("scenario", "")
            n = rec["instance"]["num_agents"]
            iseed = rec["labels"].get("instance_seed", "")
            map_base = os.path.splitext(os.path.basename(rec["instance"]["map"]))[0]
            key = (solver, rec["config"].get("weight") if solver == "ita-ecbs" else None)
            if key not in SERIES:
                continue
            values[(scenario, n, iseed, key)].append(rec["result"]["flowtime"])
            if solver == "tact" and rec["result"]["solved"]:
                lower_bound[(scenario, n, iseed)] = rec["result"]["lower_bound"]

    if not values:
        raise SystemExit("no records found; run the experiment first")

    plt.rcParams.update({"font.family": "serif", "font.size": args.fontsize})
    os.makedirs(out_dir, exist_ok=True)

    scenarios = sorted({k[0] for k in values})
    for scenario in scenarios:
        ns = sorted({k[1] for k in values if k[0] == scenario})
        xpos = {n: i for i, n in enumerate(ns)}
        fig, ax = plt.subplots(figsize=(3.4, 3.0))

        pts = defaultdict(list)   
        fails = defaultdict(list) 
        for (sc, n, iseed, key), flows in values.items():
            if sc != scenario:
                continue
            lb = lower_bound.get((sc, n, iseed))
            solved = [f for f in flows if f is not None]
            x = xpos[n] + SERIES[key][4]
            if not solved or lb is None:
                fails[key].append(x)
                continue
            pts[key].append((x, np.mean(solved) / lb))

        ymax = max((r for p in pts.values() for _, r in p), default=1.0)
        band_lo = ymax + (ymax - 1.0) * 0.10 + 1e-6
        band_hi = band_lo + (ymax - 1.0) * 0.16 + 2e-6

        ax.axhspan(band_lo, band_hi, color="#d9d9d9", zorder=0)
        ax.axhline(band_lo, color="black", linewidth=0.9)

        for key, (label, color, marker, fill, _) in SERIES.items():
            face = color if fill == "full" else "none"
            if pts.get(key):
                xs, ys = zip(*pts[key])
                ax.scatter(xs, ys, s=22, marker=marker, facecolors=face,
                           edgecolors=color, linewidths=1.0, label=label,
                           zorder=3)
            if fails.get(key):
                y = (band_lo + band_hi) / 2
                ax.scatter(fails[key], [y] * len(fails[key]), s=22,
                           marker=marker, facecolors=face, edgecolors=color,
                           linewidths=1.0, zorder=3,
                           label=None if pts.get(key) else label)

        ax.axhline(1.0, color="black", linestyle=":", linewidth=0.8)
        ax.set_ylim(bottom=1.0 - (ymax - 1.0) * 0.05, top=band_hi)
        fig.canvas.draw()
        ticks = [t for t in ax.get_yticks() if t < band_lo]
        ax.set_yticks(ticks + [(band_lo + band_hi) / 2])
        ax.set_yticklabels([f"{t:g}" for t in ticks] + ["fail"])
        ax.set_xticks(range(len(ns)))
        ax.set_xticklabels(ns)
        ax.set_xlim(-0.6, len(ns) - 0.4)
        ax.set_xlabel("agents", fontsize=args.fontsize)
        ax.set_ylabel("flowtime / LB", fontsize=args.fontsize)
        ax.set_title(f"{map_base} ({scenario.upper()})", fontsize=args.fontsize)
        fig.tight_layout()
        out = os.path.join(out_dir, f"{scenario}_{map_base}_optimality.pdf")
        fig.savefig(out, bbox_inches="tight")
        plt.close(fig)
        print(f"wrote {out}")

    from matplotlib.lines import Line2D

    handles = []
    for label, color, marker, fill, _ in SERIES.values():
        face = color if fill == "full" else "none"
        handles.append(Line2D([], [], linestyle="none", marker=marker,
                              markersize=6, markerfacecolor=face,
                              markeredgecolor=color, label=label))
    fig = plt.figure()
    leg = fig.legend(handles=handles, loc="center", ncol=len(handles),
                     frameon=False, fontsize=args.fontsize)
    fig.canvas.draw()
    bbox = leg.get_window_extent().transformed(fig.dpi_scale_trans.inverted())
    fig.set_size_inches(bbox.width + 0.1, bbox.height + 0.1)
    out = os.path.join(out_dir, "legend.pdf")
    fig.savefig(out, bbox_inches="tight")
    plt.close(fig)
    print(f"wrote {out}")


if __name__ == "__main__":
    main()
