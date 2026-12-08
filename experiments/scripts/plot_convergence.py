#!/usr/bin/env python3
"""usage:
  # anytime curves: TACT vs seq-TACT vs D-H
  python scripts/plot_convergence.py experiments/fig6_anytime/results \
      --series config.solver,config.sequential

  # sigma sweep on a runtime axis
  python scripts/plot_convergence.py experiments/fig9_sigma_p/results \
      --series config.sigma

  # P sweep on an iteration axis
  python scripts/plot_convergence.py experiments/fig9_sigma_p/results \
      --x iterations --series config.num_parallel

  # sigma annealing arms
  python scripts/plot_convergence.py experiments/fig12_annealing/results \
      --series config.sigma,config.sigma_end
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

SOLVER_STYLE = {
    ("tact",): ("TACT", "#e8000b"),
    ("tact", False): ("TACT", "#e8000b"),
    ("tact", True): ("seq-TACT", "#ff7f00"),
    ("dbs-hungarian",): ("D-H", "#1f4fff"),
    ("dbs-hungarian", False): ("D-H", "#1f4fff"),
    ("tact-lacam3",): ("TACT-LaCAM3", "#e8000b"),
    ("tact-lacam3", False): ("TACT-LaCAM3", "#e8000b"),
}
DARK2 = plt.get_cmap("Dark2").colors
SERIES_SHORT = {"num_agents": "n", "num_parallel": "P"}
GRID_POINTS = 300


def get(record, path):
    cur = record
    for part in path.split("."):
        if cur is None:
            return None
        cur = cur.get(part)
    return cur


def series_label(paths, key):
    parts = []
    for p, v in zip(paths, key):
        field = p.split(".")[-1]
        if field == "solver":
            parts.append(str(v))
        elif field == "sequential":
            continue
        elif field == "sigma_end":
            continue
        else:
            parts.append(f"{SERIES_SHORT.get(field, field)} = {v}")
    fields = [p.split(".")[-1] for p in paths]
    if "sigma" in fields and "sigma_end" in fields:
        sigma = key[fields.index("sigma")]
        end = key[fields.index("sigma_end")]
        return f"sigma = {sigma:g}" if end < 0 else f"sigma {sigma:g} -> {end:g}"
    if "sigma" in fields and len(fields) == 1:
        return f"sigma = {key[0]:g}"
    return ", ".join(parts) if parts else str(key)


def load(results_dirs, x_mode, series_paths):
    """-> {(scenario, map, n): {series_key: [runs]}} where each run is a
    sorted list of (x, best_flowtime_over_lb)."""
    data = defaultdict(lambda: defaultdict(list))
    for d in results_dirs:
        for path in glob.glob(os.path.join(d, "*.json")):
            with open(path) as f:
                rec = json.load(f)
            res = rec.get("result") or {}
            if not res.get("solved"):
                continue
            lb = res["lower_bound"]
            trace = rec.get("trace") or []
            if not trace or lb <= 0:
                continue
            panel = (
                (rec.get("labels") or {}).get("scenario", ""),
                os.path.splitext(os.path.basename(rec["instance"]["map"]))[0],
                rec["instance"]["num_agents"],
            )
            key = tuple(get(rec, p) for p in series_paths)
            pts = []
            best = float("inf")
            for t in sorted(
                trace,
                key=lambda t: t["elapsed_ms"] if x_mode == "time" else t["iteration"],
            ):
                x = t["elapsed_ms"] / 1000.0 if x_mode == "time" else t["iteration"]
                best = min(best, t["flowtime"] / lb)
                pts.append((x, best))
            data[panel][key].append(pts)
    return data


def resample(runs, grid):
    """forward-fill each run's step curve onto grid -> (mean, std) with NaN
    before a run's first point."""
    curves = np.full((len(runs), len(grid)), np.nan)
    for i, pts in enumerate(runs):
        xs = np.array([p[0] for p in pts])
        ys = np.array([p[1] for p in pts])
        idx = np.searchsorted(xs, grid, side="right") - 1
        valid = idx >= 0
        curves[i, valid] = ys[idx[valid]]
    with np.errstate(invalid="ignore"):
        return np.nanmean(curves, axis=0), np.nanstd(curves, axis=0)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("results", nargs="+")
    ap.add_argument("--x", choices=["time", "iterations"], default="time")
    ap.add_argument("--series", default="config.solver",
                    help="comma-separated record paths forming the series key")
    ap.add_argument("--out-dir", default=None)
    ap.add_argument("--fontsize", type=float, default=11)
    args = ap.parse_args()

    series_paths = args.series.split(",")
    out_dir = args.out_dir or os.path.join(
        os.path.dirname(os.path.abspath(args.results[0].rstrip("/"))), "figs"
    )
    data = load(args.results, args.x, series_paths)
    if not data:
        raise SystemExit("no records with traces found; run the experiment first")

    plt.rcParams.update({"font.family": "serif", "font.size": args.fontsize})
    os.makedirs(out_dir, exist_ok=True)

    legend_entries = {}
    for (scenario, map_base, n), per_series in sorted(data.items()):
        fig, ax = plt.subplots(figsize=(3.4, 2.6))
        xmax = max(
            pts[-1][0] for runs in per_series.values() for pts in runs if pts
        )
        if args.x == "time":
            grid = np.linspace(0.0, xmax, GRID_POINTS)
        else:
            grid = np.arange(0, int(xmax) + 1)
        keys = sorted(per_series, key=lambda k: tuple(str(v) for v in k))
        for idx, key in enumerate(keys):
            style = SOLVER_STYLE.get(key)
            if style is None:
                label = series_label(series_paths, key)
                color = DARK2[idx % len(DARK2)]
            else:
                label, color = style
            mean, std = resample(per_series[key], grid)
            ax.plot(grid, mean, "-", color=color, linewidth=1.8, label=label)
            ax.fill_between(grid, mean - std, mean + std, color=color,
                            alpha=0.2, linewidth=0)
            legend_entries[label] = color
        ax.axhline(1.0, color="black", linestyle=":", linewidth=0.8)
        ax.ticklabel_format(useOffset=False, axis="y")
        title = f"{map_base}, n = {n}" + (f" ({scenario.upper()})" if scenario else "")
        ax.set_title(title, fontsize=args.fontsize)
        ax.set_xlabel("runtime [s]" if args.x == "time" else "iterations",
                      fontsize=args.fontsize)
        ax.set_ylabel("flowtime / LB", fontsize=args.fontsize)
        fig.tight_layout()
        name = f"{scenario}_{map_base}_n{n}.pdf" if scenario else f"{map_base}_n{n}.pdf"
        out = os.path.join(out_dir, name)
        fig.savefig(out, bbox_inches="tight")
        plt.close(fig)
        print(f"wrote {out}")

    from matplotlib.patches import Patch

    handles = [Patch(facecolor=c, edgecolor="none", label=l)
               for l, c in legend_entries.items()]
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

    for (scenario, map_base, n), per_series in sorted(data.items()):
        counts = {
            (SOLVER_STYLE[k][0] if k in SOLVER_STYLE
             else series_label(series_paths, k)): len(v)
            for k, v in per_series.items()
        }
        print(f"[{scenario or '-'}] {map_base} n={n}: "
              + "; ".join(f"{k}: {c} runs" for k, c in counts.items()))


if __name__ == "__main__":
    main()
