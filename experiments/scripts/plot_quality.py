#!/usr/bin/env python3
"""usage:
  # solver comparison over agents
  python scripts/plot_quality.py experiments/fig5_main_quality/results \
      --series config.solver

  # alpha sweep, one line per number of agents
  python scripts/plot_quality.py experiments/fig8_alpha/results \
      --x config.alpha --series instance.num_agents

  # calibration objective comparison
  python scripts/plot_quality.py experiments/fig14_travel_time/results \
      --series config.objective

  # arms of the matrix comparison records
  python scripts/plot_quality.py experiments/fig1_matrix_compare/results \
      --series-paths arms.init arms.best \
      --series-labels "initial cost matrix" "calibrated cost matrix"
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
    "ssp-lacam3": ("SSP-LaCAM3", "#2ca02c", 3),
    "dbs-hungarian": ("D-H", "#984ea3", 4),
    "dbs-hungarian-lacam3": ("D-H-LaCAM3", "#1f4fff", 2),
    "tact": ("TACT", "#ff7f00", 1),
    "tact-lacam3": ("TACT-LaCAM3", "#e8000b", 5),
    "final-cost-matrix": ("final cost matrix", "#984ea3", 2),
    "ita-ecbs": ("ITA-ECBS", "#ff7f00", 4),
}
SOLVER_MARKER = {"ita-ecbs": "v"}
NUM_AGENTS_COLOR = {400: "#2ca02c", 800: "#e377c2"}
FALLBACK_PALETTE = ["#e8000b", "#1f4fff", "#2ca02c", "#ff7f00", "#984ea3",
                    "#17becf", "#8c564b", "#7f7f7f"]
X_LABEL = {"num_agents": "agents", "alpha": "alpha", "sigma": "sigma",
           "num_parallel": "P", "shared": "shared targets [%]"}
SERIES_SHORT = {"num_agents": "n", "num_parallel": "P"}


def get(record, path):
    cur = record
    for part in path.split("."):
        if cur is None:
            return None
        cur = cur.get(part)
    if isinstance(cur, str):
        try:
            return float(cur) if "." in cur else int(cur)
        except ValueError:
            pass
    return cur


def series_style(series_key, value, index):
    """-> (label, color, zorder)"""
    if isinstance(value, str) and value in SOLVER_STYLE:
        return SOLVER_STYLE[value]
    field = series_key.split(".")[-1] if series_key else ""
    if field == "num_agents" and value in NUM_AGENTS_COLOR:
        return (f"n = {value}", NUM_AGENTS_COLOR[value], index)
    short = SERIES_SHORT.get(field, field)
    label = f"{short} = {value}" if field else str(value)
    return (label, FALLBACK_PALETTE[index % len(FALLBACK_PALETTE)], index)


def load(results_dirs, x_path, series_path, series_paths, panel_by=None):
    """-> {(scenario, map): {series_value: {x: [ratio]}}}, unsolved count"""
    data = defaultdict(lambda: defaultdict(lambda: defaultdict(list)))
    unsolved = 0
    files = []
    for d in results_dirs:
        files.extend(glob.glob(os.path.join(d, "*.json")))
    for path in files:
        with open(path) as f:
            rec = json.load(f)
        scenario = (rec.get("labels") or {}).get("scenario", "")
        map_base = os.path.splitext(os.path.basename(rec["instance"]["map"]))[0]
        extra = get(rec, panel_by) if panel_by else None
        panel = (scenario, map_base, extra)
        x = get(rec, x_path)
        if series_paths:
            lb = get(rec, "revision.lower_bound") or get(
                rec, "result.lower_bound"
            )
            for sp in series_paths:
                arm = get(rec, sp)
                if arm is None or arm.get("flowtime") is None:
                    unsolved += 1
                    continue
                data[panel][sp][x].append(arm["flowtime"] / lb)
        else:
            res = rec["result"]
            if not res["solved"]:
                unsolved += 1
                print(f"warning: unsolved run skipped: {os.path.basename(path)}")
                continue
            key = get(rec, series_path)
            data[panel][key][x].append(res["flowtime"] / res["lower_bound"])
    return data, unsolved


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("results", nargs="+", help="results directories")
    ap.add_argument("--x", default="instance.num_agents")
    ap.add_argument("--series", default="config.solver")
    ap.add_argument("--series-paths", nargs="+", default=None,
                    help="plot these record paths as the series instead of "
                         "grouping by --series (e.g. arms.init arms.best)")
    ap.add_argument("--series-labels", nargs="+", default=None,
                    help="display names for --series-paths, in order")
    ap.add_argument("--out-dir", default=None,
                    help="default: <first results dir>/../figs")
    ap.add_argument("--panel-by", default=None,
                    help="extra record path splitting the panels, e.g. "
                         "instance.num_agents")
    ap.add_argument("--band", choices=["std", "minmax"], default="std")
    ap.add_argument("--fontsize", type=float, default=11)
    args = ap.parse_args()

    out_dir = args.out_dir or os.path.join(
        os.path.dirname(os.path.abspath(args.results[0].rstrip("/"))), "figs"
    )
    data, unsolved = load(args.results, args.x, args.series, args.series_paths,
                          args.panel_by)
    if not data:
        raise SystemExit("no records found; run the experiment first")

    plt.rcParams.update({"font.family": "serif", "font.size": args.fontsize})
    os.makedirs(out_dir, exist_ok=True)

    path_labels = {}
    if args.series_paths:
        labels = args.series_labels or [p.split(".")[-1] for p in args.series_paths]
        path_labels = dict(zip(args.series_paths, labels))

    legend_entries = {}
    for (scenario, map_base, extra), per_series in sorted(
        data.items(), key=lambda kv: tuple(str(x) for x in kv[0])
    ):
        suffix = ""
        if extra is not None:
            field = args.panel_by.split(".")[-1]
            short = SERIES_SHORT.get(field, field)
            suffix = f", {short} = {extra}"
        fig, ax = plt.subplots(figsize=(3.0, 3.0))
        keys = sorted(per_series, key=lambda v: (str(type(v)), v))
        for idx, key in enumerate(keys):
            label, color, zorder = series_style(
                "" if args.series_paths else args.series, key, idx
            )
            if args.series_paths:
                label = path_labels.get(key, label)
                color = FALLBACK_PALETTE[
                    args.series_paths.index(key) % len(FALLBACK_PALETTE)
                ]
            by_x = per_series[key]
            marker = SOLVER_MARKER.get(key, "o") if isinstance(key, str) else "o"
            xs = sorted(by_x)
            means = np.array([np.mean(by_x[x]) for x in xs])
            if args.band == "std":
                stds = np.array([np.std(by_x[x]) for x in xs])
                lo, hi = means - stds, means + stds
            else:
                lo = np.array([np.min(by_x[x]) for x in xs])
                hi = np.array([np.max(by_x[x]) for x in xs])
            ax.plot(xs, means, "-", marker=marker, color=color,
                    markersize=4.5 if marker == "v" else 3.5,
                    linewidth=1.8, markeredgecolor="black",
                    markeredgewidth=0.4, zorder=zorder, label=label)
            ax.fill_between(xs, lo, hi, color=color,
                            alpha=0.2, linewidth=0, zorder=zorder)
            legend_entries[label] = color
        ax.axhline(1.0, color="black", linestyle=":", linewidth=0.8)
        ax.ticklabel_format(useOffset=False, axis="y")
        title = f"{map_base} ({scenario.upper()})" if scenario else map_base
        ax.set_title(title + suffix, fontsize=args.fontsize)
        ax.set_xlabel(X_LABEL.get(args.x.split(".")[-1], args.x.split(".")[-1]),
                      fontsize=args.fontsize)
        ax.set_ylabel("flowtime / LB", fontsize=args.fontsize)
        fig.tight_layout()
        name = f"{scenario}_{map_base}.pdf" if scenario else f"{map_base}.pdf"
        if extra is not None:
            name = name.replace(".pdf", f"_{extra}.pdf")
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

    for (scenario, map_base, extra), per_series in sorted(
        data.items(), key=lambda kv: tuple(str(x) for x in kv[0])
    ):
        counts = {
            str(k): sorted((x, len(v)) for x, v in by_x.items())
            for k, by_x in per_series.items()
        }
        print(f"[{scenario or '-'}] {map_base}: "
              + "; ".join(f"{k}={c}" for k, c in counts.items()))
    if unsolved:
        print(f"warning: {unsolved} unsolved entr(y/ies) excluded")


if __name__ == "__main__":
    main()
