# TACT

**Target Assignment with Calibrated Travel costs**

The code repository for [_Travel Cost Calibration for Multi-Agent Target Assignment and Pathfinding_](https://arxiv.org/abs/2611.09396) (AAAI-27).

## Demo

![TACT demo](assets/tact.gif)

## Requirements

- Rust
- C++ toolchain with CMake

## Quick example

1. Build:

```bash
cargo build --release
```

2. Create the output directory:

```bash
mkdir results
```

3. Generate a target assignment matrix:

```bash
./target/release/tact gen-ta --map map/random-64-64-20.map \
    --num-agents 400 --k 10 --seed 1 \
    --hotspot --num-clusters 1 --cluster-radius 35 \
    --targets-per-cluster 10 --avoid-distance 0 --hotspot-center random \
    --out results/instance.matrix
```

4. Solve the instance with TACT:

```bash
./target/release/tact solve --map map/random-64-64-20.map \
    --ta results/instance.matrix --solver tact \
    --time-limit-sec 1 --seed 0 \
    --result-out results/run.json
```

## Parameters

The algorithm parameters of TACT default to the paper setting.

| parameter                     | default                                         | `tact solve` option | `experiments/run.sh` variable |
| ----------------------------- | ----------------------------------------------- | ------------------- | ----------------------------- |
| learning rate `alpha`         | 0.2                                             | `--alpha`           | `ALPHA`                       |
| noise scale `sigma`           | 5                                               | `--sigma`           | `SIGMA`                       |
| final noise scale `sigma_end` | -1 (annealing disabled; `sigma` stays constant) | `--sigma-end`       | `SIGMA_END`                   |
| candidates per iteration `P`  | 8                                               | `--num-parallel`    | `P`                           |

The scenario parameters below is the one used by the paper and is embedded in `experiments/fig5_main_quality/run.sh`.

EQ-DIST distance `d` per map (the median pairwise shortest-path distance of the map):

| map                    | d   |
| ---------------------- | --- |
| maze-32-32-4           | 40  |
| random-64-64-20        | 43  |
| warehouse-10-20-10-2-1 | 76  |
| ost003d                | 143 |
| warehouse-20-40-10-2-1 | 154 |
| lak303d                | 173 |
| Paris_1_256            | 183 |
| den520d                | 187 |

HOTSPOT radius `r` per map and number of agents `n` (grows with `n` so the hotspot holds enough free vertices for the target sets):

| map          | n=50 | 100 | 150 | 200 |
| ------------ | ---- | --- | --- | --- |
| maze-32-32-4 | 8    | 14  | 18  | 22  |

| map                    | n=200 | 400 | 600 | 800 |
| ---------------------- | ----- | --- | --- | --- |
| random-64-64-20        | 20    | 35  | 45  | 55  |
| warehouse-10-20-10-2-1 | 16    | 26  | 36  | 45  |
| ost003d                | 20    | 30  | 45  | 60  |
| warehouse-20-40-10-2-1 | 21    | 32  | 41  | 48  |
| lak303d                | 30    | 45  | 55  | 60  |
| Paris_1_256            | 19    | 30  | 39  | 48  |
| den520d                | 50    | 55  | 70  | 85  |

## Citation

```bibtex
@article{kumagai2027tact,
  title={Travel Cost Calibration for Multi-Agent Target Assignment and Pathfinding},
  author={Kumagai, Yu and Banno, Ryohei and Okumura, Keisuke},
  journal={Proceedings of the AAAI Conference on Artificial Intelligence},
  year={2027}
}
```

## License

MIT.
