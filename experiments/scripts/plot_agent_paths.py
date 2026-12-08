#!/usr/bin/env python3
"""
usage:
  python scripts/plot_agent_paths.py results/matrix_trace/equidist_small/random-10-10-20_n10 \
      --out results/matrix_trace/figs
"""

import argparse
import colorsys
import glob
import os
from collections import deque

import matplotlib

matplotlib.use("Agg")
import matplotlib.patheffects as pe
import matplotlib.pyplot as plt
import numpy as np

OBSTACLE = "#1a1a1a"
GRID = "#d0d0d0"
DELAY_RED = "#d7301f"   
DELAY_BLUE = "#2166ac"  
PANEL_W = 3.4


def load_map(path):
    """MovingAI .map -> (free mask (h,w), vertex id -> (y,x))。
    vertex ids follow the free-cell row-major numbering of mapf-rs Graph::from_movingai_file.
    """
    with open(path) as f:
        lines = [ln.rstrip("\n").rstrip("\r") for ln in f]
    h = w = body_at = None
    for i, ln in enumerate(lines):
        if ln.startswith("height"):
            h = int(ln.split()[1])
        elif ln.startswith("width"):
            w = int(ln.split()[1])
        elif ln.strip() == "map":
            body_at = i + 1
            break
    free = np.zeros((h, w), dtype=bool)
    id2yx = []
    for y in range(h):
        for x, ch in enumerate(lines[body_at + y][:w]):
            if ch in "T@":
                continue
            free[y, x] = True
            id2yx.append((y, x))
    return free, id2yx


def load_paths(d):
    by_round = {}
    with open(os.path.join(d, "paths.csv")) as f:
        assert f.readline().strip() == "iteration,agent,path"
        for line in f:
            r, a, path = line.rstrip("\n").split(",")
            by_round.setdefault(int(r), {})[int(a)] = [
                int(v) for v in path.split(" ")
            ]
    return sorted(
        (r, [agents[a] for a in sorted(agents)]) for r, agents in by_round.items()
    )


def load_soc_improvements(d):
    out = []
    with open(os.path.join(d, "assigns.csv")) as f:
        assert f.readline().strip() == "iteration,candidate,sol,soc,improved,targets"
        for line in f:
            head, _targets = line.rstrip("\n").rsplit(",", 1)
            r, _slot, _sol, soc, improved = head.split(",")
            if improved == "1":
                out.append((int(r), int(soc)))
    return out


def best_so_far_at(items, r):
    cur = None
    for rr, x in items:
        if rr > r:
            break
        cur = x
    return cur


def trim_goal_wait(path):
    """trim trailing goal-wait repeats, keeping the arrival step"""
    end = len(path)
    while end > 1 and path[end - 1] == path[end - 2]:
        end -= 1
    return path[:end]


def agent_colors(n):
    """n distinguishable colors via golden-ratio hues"""
    return [colorsys.hsv_to_rgb((i * 0.61803) % 1.0, 0.80, 0.80)
            for i in range(n)]


def agent_offset(i, n):
    """small per-agent line offsets along the cell diagonal, unique in both x
    and y, kept within +-0.25 cells so markers hide the shift"""
    t = (i - (n - 1) / 2) / max(n, 1)
    return t * 0.5, t * 0.5


def draw_agent_arrow(ax, x, y, w, h):
    """black arrow (white outline) pointing at an agent start, tail placed
    toward the map interior"""
    dx = 1.7 if x < (w - 1) / 2 else -1.7
    dy = 1.7 if y < (h - 1) / 2 else -1.7
    ax.annotate("", xy=(x, y), xytext=(x + dx, y + dy),
                arrowprops=dict(arrowstyle="-|>", color="black",
                                lw=4.0, mutation_scale=30, shrinkB=10,
                                path_effects=[pe.withStroke(linewidth=7.0,
                                                            foreground="white")]),
                zorder=10)


def goal_dists(free, id2yx, yx2id, goal):
    """BFS distances from the goal (vertex id -> dist)"""
    h, w = free.shape
    dist = {goal: 0}
    q = deque([goal])
    while q:
        u = q.popleft()
        y, x = id2yx[u]
        for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0)):
            ny, nx = y + dy, x + dx
            if 0 <= ny < h and 0 <= nx < w and free[ny, nx]:
                v = yx2id[(ny, nx)]
                if v not in dist:
                    dist[v] = dist[u] + 1
                    q.append(v)
    return dist


def interference_marks(free, id2yx, yx2id, path):
    """wait cells and detour segment midpoints of a (goal-wait-trimmed) path;
    wait = staying put, detour = a move that does not reduce the BFS
    distance to the goal"""
    dist = goal_dists(free, id2yx, yx2id, path[-1])
    marks = []  # (x, y) cell coordinates (before offsets)
    for t in range(1, len(path)):
        u, v = path[t - 1], path[t]
        if u == v:
            marks.append((id2yx[u][1], id2yx[u][0]))
        elif dist[v] != dist[u] - 1:
            marks.append(((id2yx[u][1] + id2yx[v][1]) / 2,
                          (id2yx[u][0] + id2yx[v][0]) / 2))
    return marks


def draw_panel(ax, free, id2yx, paths, fontsize, color_mode="agent",
               arrow_agent=None):
    h, w = free.shape
    # background: free = white, obstacle = black, light grid
    bg = np.ones((h, w, 3))
    bg[~free] = np.array(plt.matplotlib.colors.to_rgb(OBSTACLE))
    ax.imshow(bg, interpolation="nearest")
    for x in range(w + 1):
        ax.axvline(x - 0.5, color=GRID, lw=0.4, zorder=1)
    for y in range(h + 1):
        ax.axhline(y - 0.5, color=GRID, lw=0.4, zorder=1)

    n = len(paths)
    colors = agent_colors(n)
    yx2id = {yx: i for i, yx in enumerate(id2yx)}
    for i, path in enumerate(paths):
        p = trim_goal_wait(path)
        dx, dy = agent_offset(i, n)
        marks = interference_marks(free, id2yx, yx2id, p)
        if color_mode == "delay":
            color = DELAY_RED if marks else DELAY_BLUE
            zbump = 3 if marks else 0
        else:
            color = colors[i]
            zbump = 0
        xs = np.array([id2yx[v][1] + dx for v in p])
        ys = np.array([id2yx[v][0] + dy for v in p])
        ax.plot(xs, ys, color=color, lw=1.3, alpha=0.9,
                solid_capstyle="round", zorder=2 + zbump)
        ax.plot(id2yx[p[0]][1], id2yx[p[0]][0], "o", color=color,
                ms=17.0, mec="black", mew=1.2, zorder=3 + zbump)
        ax.plot(id2yx[p[-1]][1], id2yx[p[-1]][0], "s", color=color,
                ms=12.0, mec="black", mew=1.2, zorder=4 + zbump)
    if arrow_agent is not None and 0 <= arrow_agent < n:
        s = trim_goal_wait(paths[arrow_agent])[0]
        draw_agent_arrow(ax, id2yx[s][1], id2yx[s][0], w, h)
    ax.set_xlim(-0.5, w - 0.5)
    ax.set_ylim(h - 0.5, -0.5)
    ax.set_xticks([])
    ax.set_yticks([])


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


def process(d, snaps, out_dir, fontsize, split, ncols=None, color_mode="agent",
            arrow_agent=None):
    meta = {}
    with open(os.path.join(d, "meta.txt")) as f:
        for line in f:
            if ":" in line:
                k, v = line.split(":", 1)
                meta[k.strip()] = v.strip()
    free, id2yx = load_map(meta["map"])
    sols = load_paths(d)
    socs = load_soc_improvements(d)
    last_round = max(r for r, _ in sols)
    if snaps is None:
        snaps = [0, round(last_round * 0.5), last_round]
    elif snaps == "improve":
        keep = {r for r, soc in socs if not socs or soc <= socs[0][1]}
        snaps = [r for r, _ in sols if r in keep]
    snaps = sorted(set(min(s, last_round) for s in snaps))
    soc0 = socs[0][1] if socs else None

    if split:
        ML, MR, MT, MB = 0.50, 0.08, 0.08, 0.08
        W, H = ML + PANEL_W + MR, MB + PANEL_W + MT
        for r in snaps:
            fig = plt.figure(figsize=(W, H))
            ax = fig.add_axes([ML / W, MB / H, PANEL_W / W, PANEL_W / H])
            draw_panel(ax, free, id2yx, best_so_far_at(sols, r), fontsize,
                       color_mode, arrow_agent)
            fig.savefig(os.path.join(out_dir, f"agent_paths_iter{r}.pdf"))
            plt.close(fig)
        return

    nc = min(ncols or len(snaps), len(snaps))
    nr = (len(snaps) + nc - 1) // nc
    fig, axes = plt.subplots(nr, nc,
                             figsize=(PANEL_W * nc, (PANEL_W + 0.6) * nr),
                             constrained_layout=True, squeeze=False)
    for ax in axes.flat[len(snaps):]:
        ax.set_visible(False)
    for ax, r in zip(axes.flat, snaps):
        draw_panel(ax, free, id2yx, best_so_far_at(sols, r), fontsize,
                   color_mode, arrow_agent)
        soc = best_so_far_at(socs, r)
        if soc is not None and soc0:
            imp = (soc0 - soc) / soc0 * 100.0
            ax.set_title(f"iteration {r}\ncost improvement {imp:.1f}%",
                         fontsize=fontsize)
        else:
            ax.set_title(f"iteration {r}", fontsize=fontsize)
    fig.savefig(os.path.join(out_dir, "agent_paths.pdf"), bbox_inches="tight")
    plt.close(fig)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dirs", nargs="+", help="trace dirs (glob ok)")
    ap.add_argument("--out", required=True, help="output root for the PDFs")
    ap.add_argument("--snaps", default=None,
                    help="comma-separated snapshot rounds, e.g. 0,32,935, "
                         "a range like 1-10, or 'improve' for exactly the "
                         "iterations where the best solution improved "
                         "(default: 0, mid, last improvement round)")
    ap.add_argument("--ncols", type=int, default=None,
                    help="panels per row (default: all in one row)")
    ap.add_argument("--split", action="store_true",
                    help="write one map-only PDF per iteration "
                         "(agent_paths_iter<r>.pdf, no title/axes) instead "
                         "of the 3-panel figure")
    ap.add_argument("--flat", action="store_true",
                    help="write directly into --out (no <scenario>/<name> "
                         "subdirectories)")
    ap.add_argument("--color-mode", choices=["agent", "delay"], default="agent",
                    help="agent: one color per agent; "
                         "delay: delayed paths red, clean paths blue")
    ap.add_argument("--arrow-agent", type=int, default=None,
                    help="draw a black arrow pointing at this agent's start "
                         "(1-based, matching the matrix row) in every panel")
    ap.add_argument("--fontsize", type=float, default=16)
    args = ap.parse_args()
    plt.rcParams.update({"font.family": "serif",
                         "font.serif": ["Times New Roman", "Times", "STIXGeneral"],
                         "mathtext.fontset": "stix"})
    snaps = parse_snaps(args.snaps)
    dirs = []
    for pat in args.dirs:
        dirs.extend(sorted(glob.glob(pat)))
    dirs = [d for d in dirs if os.path.isfile(os.path.join(d, "paths.csv"))]
    if not dirs:
        raise SystemExit("no trace dirs with paths.csv found")
    for d in dirs:
        scen = os.path.basename(os.path.dirname(os.path.abspath(d)))
        name = os.path.basename(os.path.abspath(d))
        out_dir = args.out if args.flat else os.path.join(args.out, scen, name)
        os.makedirs(out_dir, exist_ok=True)
        arrow = args.arrow_agent - 1 if args.arrow_agent is not None else None
        process(d, snaps, out_dir, args.fontsize, args.split, args.ncols,
                args.color_mode, arrow)
        what = "agent_paths_iter*.pdf" if args.split else "agent_paths.pdf"
        print(f"{scen}/{name}: {what} -> {out_dir}")


if __name__ == "__main__":
    main()
