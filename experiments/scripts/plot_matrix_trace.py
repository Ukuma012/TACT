#!/usr/bin/env python3
"""
usage:
  python scripts/plot_matrix_trace.py results/matrix_trace/clustered/ost003d_n200 --out figs/
"""

import argparse
import glob
import os

import matplotlib

matplotlib.use("Agg")
import matplotlib.colors as mcolors
import matplotlib.pyplot as plt
import numpy as np

SEQ_CMAP = mcolors.LinearSegmentedColormap.from_list(
    "premium", ["#fff6f4", "#ffc9b9", "#fd8a64", "#ee3b26", "#a50f15"]
)
MARK = "#000000"  
UNOBS_GRAY = "#e4e4e9"  
CELL_GRID = "#b7b7bf"  
CELL_GROUT = "#bbada0"  
HL_GRAY = "#8a8a8a"  

MAX_ROWS = 30
PANEL_W, FIG_H = 3.6, 3.4


def load_trace(d):
    meta = {}
    with open(os.path.join(d, "meta.txt")) as f:
        for line in f:
            if ":" in line:
                k, v = line.split(":", 1)
                meta[k.strip()] = v.strip()

    init_rows = {}
    with open(os.path.join(d, "init.csv")) as f:
        assert f.readline().strip() == "agent,target,cost"
        for line in f:
            a, t, c = line.strip().split(",")
            init_rows.setdefault(int(a), {})[int(t)] = float(c)
    n = max(init_rows) + 1
    init = [init_rows.get(a, {}) for a in range(n)]

    upd = np.genfromtxt(
        os.path.join(d, "updates.csv"), delimiter=",", skip_header=1,
        dtype=[("iteration", "i8"), ("agent", "i8"), ("target", "i8"),
               ("obs", "f8"), ("before", "f8"), ("after", "f8")],
    )
    upd = np.atleast_1d(upd)

    best_so_far = []
    selected = {}
    with open(os.path.join(d, "assigns.csv")) as f:
        assert f.readline().strip() == "iteration,candidate,sol,soc,improved,targets"
        for line in f:
            head, targets = line.rstrip("\n").rsplit(",", 1)
            r, _slot, sol, soc, improved = head.split(",")
            r = int(r)
            if r not in selected:
                selected[r] = targets
            if improved == "1":
                best_so_far.append((r, int(sol), int(soc), targets))

    return meta, init, upd, best_so_far, selected


def parse_targets(s):
    return np.array(s.split(" "), dtype=np.int64)


def parse_snaps(s):
    """parse "0,32,449", ranges "1-10", mixes, or "improve" (improving iterations only)"""
    if s is None or s == "improve":
        return s
    out = []
    for part in s.split(","):
        if "-" in part:
            lo, hi = part.split("-")
            out.extend(range(int(lo), int(hi) + 1))
        else:
            out.append(int(part))
    return out


def draw_cell_grid(ax, n_rows, k, color=CELL_GRID, lw=0.5):
    """draw borders on every cell (--mark grid / thick), inner edges only for thick"""
    inner = lw > 1.0
    xs = range(1, k) if inner else range(k + 1)
    ys = range(1, n_rows) if inner else range(n_rows + 1)
    for x in xs:
        ax.axvline(x - 0.5, color=color, lw=lw, zorder=2,
                   solid_capstyle="butt")
    for y in ys:
        ax.axhline(y - 0.5, color=color, lw=lw, zorder=2,
                   solid_capstyle="butt")


def draw_selection(ax, goals, ranks, row_pos, mark):
    """marker for the cells assigned at that iteration (frame / grid / thick / dot)"""
    for a, t in enumerate(goals):
        if a not in row_pos:
            continue
        x, y = ranks[a][t], row_pos[a]
        if mark == "dot":
            ax.add_patch(plt.Circle((x, y), 0.30, facecolor=MARK,
                                    edgecolor="white", linewidth=0.8,
                                    zorder=4))
        else:
            lw = {"grid": 2.2, "thick": 3.0}.get(mark, 1.3)
            ax.add_patch(plt.Rectangle((x - 0.5, y - 0.5), 1.0, 1.0,
                                       fill=False, edgecolor=MARK,
                                       linewidth=lw, zorder=4,
                                       clip_on=False))


def style_hl_row(ax, hl_row):
    """--hl-row: gray out ticks/spines, keep only the highlighted row label black"""
    ax.tick_params(colors=HL_GRAY)
    for sp in ax.spines.values():
        sp.set_color(HL_GRAY)
    for lab in ax.get_yticklabels():
        if lab.get_text() == str(hl_row):
            lab.set_color("black")
            lab.set_fontweight("bold")
            lab.set_fontsize(lab.get_fontsize() * 1.35)


def candidate_ranks(init):
    """per agent: candidate target -> rank by ascending initial cost"""
    ranks = []
    for row in init:
        entries = sorted(row.items(), key=lambda kv: (kv[1], kv[0]))
        ranks.append({t: r for r, (t, _) in enumerate(entries)})
    return ranks


def fig_heatmap(meta, init, upd, best_so_far, selected, out_pdf, fontsize,
                max_rows=MAX_ROWS, snaps=None, split=False, fig_h=FIG_H,
                ncols=None, mark="frame", hl_row=None):
    """Snapshot heatmaps of estimate - init.

    Each panel shows the matrix that the assignment of that iteration saw,
    i.e. before folding in the observations of that iteration; iteration 0
    is the plain initial distances.
    """
    n = len(init)
    ranks = candidate_ranks(init)
    counts = np.array([len(r) for r in ranks])
    k = max(len(r) for r in ranks)
    valid = np.arange(k)[None, :] < counts[:, None]
    last_round = int(upd["iteration"].max()) if len(upd) else 0
    if snaps is None:
        snaps = [0, round(last_round * 0.5), last_round]
    elif snaps == "improve":
        soc0 = best_so_far[0][2] if best_so_far else None
        snaps = [r for r, _sol, soc, _t in best_so_far if soc <= soc0]
    snaps = sorted(set(min(s, last_round) for s in snaps))

    order = np.arange(n)
    sampled = False
    if max_rows is not None and n > max_rows:
        idx = np.round(np.linspace(0, n - 1, max_rows)).astype(np.int64)
        order = order[idx]
        sampled = True
    row_pos = {a: i for i, a in enumerate(order)}

    cur = np.zeros((n, k))
    observed = np.zeros((n, k), dtype=bool)
    snap_mats, snap_obs, snap_assign, snap_sel = [], [], [], []
    bsf_iter = iter(best_so_far)
    bsf_cur, bsf_next = None, next(bsf_iter, None)
    ui = 0
    rounds_col, agents_col = upd["iteration"], upd["agent"]
    targets_col, after_col = upd["target"], upd["after"]
    for r in range(last_round + 1):
        while bsf_next is not None and bsf_next[0] <= r:
            bsf_cur, bsf_next = bsf_next, next(bsf_iter, None)
        if r in snaps:
            m = cur.copy()
            m[~valid] = np.nan
            snap_mats.append(m)
            snap_obs.append(observed.copy())
            snap_assign.append(bsf_cur)
            snap_sel.append(selected.get(r))
        while ui < len(upd) and rounds_col[ui] == r:
            a, t = int(agents_col[ui]), int(targets_col[ui])
            cur[a, ranks[a][t]] = after_col[ui] - init[a][t]
            observed[a, ranks[a][t]] = True
            ui += 1

    pos = np.concatenate([m[np.isfinite(m) & (m > 0)] for m in snap_mats])
    vmax = float(np.percentile(pos, 98)) if len(pos) else 1.0
    vmax = vmax if vmax > 0 else 1.0

    n_rows = len(order)
    panel_w = max(1.2, fig_h * k / n_rows)
    title_w = 0.15 * fontsize
    if split:
        ML, MR, MT, MB = 0.50, 0.08, 0.08, 0.42
        plot_h = fig_h
        plot_w = plot_h * k / n_rows
        W, H = ML + plot_w + MR, MB + plot_h + MT
        out_dir = os.path.dirname(out_pdf)
        gray_rgba = np.array(mcolors.to_rgba(UNOBS_GRAY))
        for r, mat, obs, sel in zip(snaps, snap_mats, snap_obs, snap_sel):
            fig = plt.figure(figsize=(W, H))
            ax = fig.add_axes([ML / W, MB / H, plot_w / W, plot_h / H])
            base = np.zeros((n_rows, k, 4))
            base[valid[order] & ~obs[order]] = gray_rgba
            ax.imshow(base, aspect="equal", interpolation="nearest")
            disp = mat[order].copy()
            disp[~obs[order]] = np.nan
            ax.imshow(disp, aspect="equal", cmap=SEQ_CMAP,
                      vmin=0.0, vmax=vmax, interpolation="nearest")
            if mark == "grid":
                draw_cell_grid(ax, n_rows, k)
            elif mark == "thick":
                draw_cell_grid(ax, n_rows, k, CELL_GROUT, 3.2)
            if sel is not None:
                draw_selection(ax, parse_targets(sel), ranks, row_pos, mark)
            xticks = (list(range(k)) if k <= 12
                      else list(range(0, k, max(2, k // 5))))
            ax.set_xticks(xticks)
            ax.set_xticklabels([str(x + 1) for x in xticks])
            yticks = (list(range(n_rows)) if n_rows <= 12
                      else [0] + list(range(4, n_rows, 5)))
            ax.set_yticks(yticks)
            ax.set_yticklabels([str(y + 1) for y in yticks])
            ax.tick_params(labelsize=fontsize)
            if hl_row is not None:
                style_hl_row(ax, hl_row)
            fig.savefig(os.path.join(out_dir, f"matrix_iter{r}.pdf"))
            plt.close(fig)
        fig = plt.figure(figsize=(1.1, H))
        cax = fig.add_axes([0.05, MB / H, 0.25, plot_h / H])
        sm = plt.cm.ScalarMappable(cmap=SEQ_CMAP,
                                   norm=mcolors.Normalize(0.0, vmax))
        cb = fig.colorbar(sm, cax=cax, extend="max")
        cb.set_label("estimated interference cost", fontsize=fontsize)
        cb.ax.tick_params(labelsize=fontsize)
        fig.savefig(os.path.join(out_dir, "matrix_colorbar.pdf"))
        plt.close(fig)
        return snaps, snap_assign
    nc = min(ncols or len(snaps), len(snaps))
    nr = (len(snaps) + nc - 1) // nc
    fig, axes = plt.subplots(nr, nc,
                             figsize=(max(panel_w, title_w) * nc + 1.4,
                                      fig_h * nr),
                             sharey=True, constrained_layout=True,
                             squeeze=False)
    for ax in axes.flat[len(snaps):]:
        ax.set_visible(False)
    gray_rgba = np.array(mcolors.to_rgba(UNOBS_GRAY))
    soc0 = best_so_far[0][2] if best_so_far else None
    for ax, r, mat, obs, bsf, sel in zip(axes.flat, snaps, snap_mats,
                                         snap_obs, snap_assign, snap_sel):
        base = np.zeros((n_rows, k, 4))
        base[valid[order] & ~obs[order]] = gray_rgba
        ax.imshow(base, aspect="equal", interpolation="nearest")
        disp = mat[order].copy()
        disp[~obs[order]] = np.nan
        im = ax.imshow(disp, aspect="equal", cmap=SEQ_CMAP,
                       vmin=0.0, vmax=vmax, interpolation="nearest")
        if mark == "grid":
            draw_cell_grid(ax, n_rows, k)
        elif mark == "thick":
            draw_cell_grid(ax, n_rows, k, CELL_GROUT, 3.2)
        if sel is not None:
            draw_selection(ax, parse_targets(sel), ranks, row_pos, mark)
        if bsf is not None and soc0:
            imp = (soc0 - bsf[2]) / soc0 * 100.0
            ax.set_title(f"iteration {r}\ncost improvement {imp:.1f}%",
                         fontsize=fontsize)
        else:
            ax.set_title(f"iteration {r}", fontsize=fontsize)
        ax.set_xlabel("candidate rank", fontsize=fontsize)
        xticks = (list(range(k)) if k <= 12
                  else list(range(0, k, max(2, k // 5))))
        ax.set_xticks(xticks)
        ax.set_xticklabels([str(x + 1) for x in xticks])
        ax.tick_params(labelsize=fontsize)
    if sampled:
        ylab = f"agent ({len(order)} of {n} sampled)"
    else:
        ylab = "agent"
    yticks = (list(range(n_rows)) if n_rows <= 12
              else [0] + list(range(4, n_rows, 5)))
    for row in axes:
        row[0].set_ylabel(ylab, fontsize=fontsize)
        row[0].set_yticks(yticks)
        row[0].set_yticklabels([str(y + 1) for y in yticks])
    if hl_row is not None:
        for ax in axes.flat:
            if ax.get_visible():
                style_hl_row(ax, hl_row)
    cb = fig.colorbar(im, ax=axes, shrink=0.85, pad=0.01, extend="max")
    cb.set_label("estimated interference cost", fontsize=fontsize)
    cb.ax.tick_params(labelsize=fontsize)
    fig.savefig(out_pdf)
    plt.close(fig)


def process(d, out_root, fontsize, snaps=None, max_rows=MAX_ROWS,
            split=False, flat=False, fig_h=FIG_H, ncols=None, mark="frame",
            hl_row=None):
    meta, init, upd, best_so_far, selected = load_trace(d)
    scen = os.path.basename(os.path.dirname(os.path.abspath(d)))
    name = os.path.basename(os.path.abspath(d))
    out_dir = out_root if flat else os.path.join(out_root, scen, name)
    os.makedirs(out_dir, exist_ok=True)

    fig_heatmap(meta, init, upd, best_so_far, selected,
                os.path.join(out_dir, "heatmap.pdf"), fontsize,
                max_rows=max_rows, snaps=snaps, split=split, fig_h=fig_h,
                ncols=ncols, mark=mark, hl_row=hl_row)
    what = "matrix_iter*.pdf" if split else "heatmap.pdf"
    print(f"{scen}/{name}: {what} -> {out_dir}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dirs", nargs="+", help="trace dirs (glob ok)")
    ap.add_argument("--out", required=True, help="output root for the PDFs")
    ap.add_argument("--split", action="store_true",
                    help="write one PDF per iteration (matrix_iter<r>.pdf, "
                         "no title/colorbar, shared scale) plus "
                         "matrix_colorbar.pdf instead of the 3-panel figure")
    ap.add_argument("--flat", action="store_true",
                    help="write directly into --out (no <scenario>/<name> "
                         "subdirectories)")
    ap.add_argument("--fig-height", type=float, default=FIG_H,
                    help=f"panel figure height in inches (default {FIG_H}; "
                         "smaller = vertically squashed panels)")
    ap.add_argument("--max-rows", type=int, default=MAX_ROWS,
                    help=f"agent rows before equidistant sampling kicks in "
                         f"(default: {MAX_ROWS})")
    ap.add_argument("--snaps", default=None,
                    help="comma-separated snapshot rounds, e.g. 0,32,128,449, "
                         "a range like 1-10, or 'improve' for exactly the "
                         "iterations where the best solution improved "
                         "(default: 0, mid, last; values beyond the last "
                         "round clamp to it)")
    ap.add_argument("--ncols", type=int, default=None,
                    help="panels per row (default: all in one row)")
    ap.add_argument("--mark", choices=["frame", "grid", "thick", "dot"],
                    default="frame",
                    help="marker for assigned cells: frame, grid, thick, or dot")
    ap.add_argument("--hl-row", type=int, default=None,
                    help="highlight this agent row (1-based)")
    ap.add_argument("--fontsize", type=float, default=16,
                    help="label/tick font size (default: 16; the figure is "
                         "~2.6x wider than the single-column plots, so 16 "
                         "matches their apparent size at print width)")
    args = ap.parse_args()
    plt.rcParams.update({"font.family": "serif",
                         "font.serif": ["Times New Roman", "Times", "STIXGeneral"],
                         "mathtext.fontset": "stix"})
    dirs = []
    for pat in args.dirs:
        dirs.extend(sorted(glob.glob(pat)))
    dirs = [d for d in dirs if os.path.isfile(os.path.join(d, "updates.csv"))]
    if not dirs:
        raise SystemExit("no trace dirs found")
    snaps = parse_snaps(args.snaps)
    for d in dirs:
        process(d, args.out, args.fontsize, snaps=snaps,
                max_rows=args.max_rows, split=args.split, flat=args.flat,
                fig_h=args.fig_height, ncols=args.ncols, mark=args.mark,
                hl_row=args.hl_row)


if __name__ == "__main__":
    main()
