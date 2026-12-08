#!/usr/bin/env python3
"""
Usage:
    python3 scripts/gen_shared_ta.py --map map/random-32-32-10.map \
        --num-agents 100 --k 5 --shared-percent 60 --seed 1 \
        --out matrix/random-32-32-10/agents100/shared_s60_k5/seed1.matrix
"""
import argparse
import os
import random


def load_free_cells(map_path):
    with open(map_path) as f:
        lines = f.read().splitlines()
    height = int(lines[1].split()[1])
    n_free = sum(1 for row in lines[4:4 + height] for ch in row if ch not in "@T")
    # vertex id = sequential index among traversable cells, row-major
    return list(range(n_free))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--map", required=True)
    ap.add_argument("--num-agents", type=int, required=True)
    ap.add_argument("--k", type=int, required=True)
    ap.add_argument("--shared-percent", type=int, required=True)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--out", required=True)
    args = ap.parse_args()

    cells = load_free_cells(args.map)
    n, k = args.num_agents, args.k
    common = min(k - 1, k * args.shared_percent // 100)
    unique = k - common  # includes the one guaranteed private goal
    need = 2 * n + common + n * (unique - 1)
    if need > len(cells):
        raise SystemExit(
            f"map too small: need {need} cells "
            f"(N={n}, K={k}, shared={args.shared_percent}%), "
            f"have {len(cells)} traversable cells")

    rng = random.Random(args.seed)
    pool = cells[:]
    rng.shuffle(pool)
    starts = pool[:n]
    rest = pool[n:]
    commons = rest[:common]
    rest = rest[common:]
    ta = []
    for i in range(n):
        private = rest[i * unique:(i + 1) * unique]
        ta.append(sorted(set(commons) | set(private)))

    os.makedirs(os.path.dirname(args.out), exist_ok=True)
    with open(args.out, "w") as f:
        f.write(f"# seed: {args.seed}\n")
        f.write(f"# map: {os.path.abspath(args.map)}\n")
        f.write(f"# n: {n}\n")
        f.write("Start positions: " + " ".join(map(str, starts)) + "\n")
        for targets in ta:
            f.write(" ".join(map(str, targets)) + "\n")
    print(f"wrote {args.out} (common={common}, unique/agent={unique})")


if __name__ == "__main__":
    main()
