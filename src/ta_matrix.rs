use std::{
    collections::{HashSet, VecDeque},
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
    path::Path,
};

use crate::graph::{Graph, coord, neighbors};
use crate::rng::{Rng, sample};

pub type TargetAssignment = Vec<HashSet<usize>>;

fn largest_component_mask(graph: &Graph) -> Vec<bool> {
    let n = graph.num_vertices();
    let mut comp = vec![usize::MAX; n];
    let mut num_comps = 0;
    let mut sizes: Vec<usize> = Vec::new();
    for root in 0..n {
        if comp[root] != usize::MAX {
            continue;
        }
        let id = num_comps;
        num_comps += 1;
        let mut size = 1;
        comp[root] = id;
        let mut queue: VecDeque<usize> = VecDeque::new();
        queue.push_back(root);
        while let Some(u) = queue.pop_front() {
            for w in neighbors(graph, u) {
                if comp[w] == usize::MAX {
                    comp[w] = id;
                    size += 1;
                    queue.push_back(w);
                }
            }
        }
        sizes.push(size);
    }
    let largest = sizes
        .iter()
        .enumerate()
        .max_by_key(|&(_, s)| *s)
        .map(|(i, _)| i)
        .unwrap_or(0);
    comp.into_iter().map(|c| c == largest).collect()
}

pub fn generate_random(
    graph: &Graph,
    num_agents: usize,
    k: usize,
    seed: u64,
) -> (Vec<usize>, TargetAssignment) {
    let mut rng = Rng::new(seed);
    let n = graph.num_vertices();
    let in_main = largest_component_mask(graph);

    let mut start_indexes: Vec<usize> = (0..n).filter(|&v| in_main[v]).collect();
    rng.shuffle(&mut start_indexes);
    let starts: Vec<usize> = start_indexes.into_iter().take(num_agents).collect();

    let vertex_ids: Vec<usize> = (0..n).filter(|&v| in_main[v]).collect();
    let ta: TargetAssignment = (0..num_agents)
        .map(|_| sample(&mut rng, &vertex_ids, k).into_iter().collect())
        .collect();

    (starts, ta)
}

pub fn generate_eq_dist(
    graph: &Graph,
    num_agents: usize,
    k: usize,
    dist: Option<usize>,
    seed: u64,
) -> (Vec<usize>, TargetAssignment) {
    let mut rng = Rng::new(seed);
    let n = graph.num_vertices();
    let in_main = largest_component_mask(graph);

    let mut candidates: Vec<usize> = (0..n).filter(|&v| in_main[v]).collect();
    rng.shuffle(&mut candidates);

    let mut starts: Vec<usize> = Vec::with_capacity(num_agents);
    let mut chosen_dists: Vec<usize> = Vec::with_capacity(num_agents);
    let mut skipped = 0;
    let mut ta: TargetAssignment = Vec::with_capacity(num_agents);
    for &start in &candidates {
        if starts.len() >= num_agents {
            break;
        }
        let mut d = vec![usize::MAX; n];
        d[start] = 0;
        let mut queue: VecDeque<usize> = VecDeque::new();
        queue.push_back(start);
        let mut max_d = 0;
        while let Some(u) = queue.pop_front() {
            for w in neighbors(graph, u) {
                if d[w] == usize::MAX {
                    d[w] = d[u] + 1;
                    max_d = max_d.max(d[w]);
                    queue.push_back(w);
                }
            }
        }
        let mut rings: Vec<Vec<usize>> = vec![Vec::new(); max_d + 1];
        for v in 0..n {
            if v != start && d[v] != usize::MAX {
                rings[d[v]].push(v);
            }
        }
        let ring_d = match dist {
            Some(fixed) => fixed,
            None => {
                let feasible: Vec<usize> = (1..=max_d).filter(|&r| rings[r].len() >= k).collect();
                assert!(
                    !feasible.is_empty(),
                    "no BFS ring around start {} holds {} targets",
                    start,
                    k
                );
                feasible[rng.below(feasible.len())]
            }
        };
        let ring = rings.get(ring_d).map(Vec::as_slice).unwrap_or(&[]);
        if ring.len() < k {
            skipped += 1;
            continue;
        }
        starts.push(start);
        chosen_dists.push(ring_d);
        ta.push(sample(&mut rng, ring, k).into_iter().collect());
    }
    assert!(
        starts.len() == num_agents,
        "only {} of {} starts have a ring of >= {} vertices at distance {:?}",
        starts.len(),
        num_agents,
        k,
        dist
    );

    println!(
        "eq-dist: k={} dist={} skipped_starts={} per-agent dists={:?}",
        k,
        dist.map_or("random".to_string(), |d| d.to_string()),
        skipped,
        chosen_dists
    );

    (starts, ta)
}

pub fn sample_targets(ta: &TargetAssignment, sample_size: usize, seed: u64) -> TargetAssignment {
    let mut rng = Rng::new(seed);
    ta.iter()
        .map(|targets| {
            let mut pool: Vec<usize> = targets.iter().copied().collect();
            pool.sort_unstable();
            let take = sample_size.min(pool.len());
            sample(&mut rng, &pool, take).into_iter().collect()
        })
        .collect()
}

pub fn write_to_file<P: AsRef<Path>>(
    starts: &[usize],
    ta: &TargetAssignment,
    map_filename: &str,
    seed: u64,
    path: P,
) -> crate::error::Result<()> {
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);

    writeln!(writer, "# seed: {}", seed)?;
    writeln!(writer, "# map: {}", map_filename)?;
    writeln!(writer, "# n: {}", starts.len())?;
    write!(writer, "Start positions:")?;
    for s in starts {
        write!(writer, " {}", s)?;
    }
    writeln!(writer)?;

    for targets in ta {
        let mut sorted: Vec<usize> = targets.iter().copied().collect();
        sorted.sort_unstable();
        let line = sorted
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        writeln!(writer, "{}", line)?;
    }

    Ok(())
}

pub fn from_file<P: AsRef<Path>>(
    path: P,
) -> crate::error::Result<(Vec<usize>, TargetAssignment, usize)> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);

    let mut num_agents: usize = 0;
    let mut starts: Vec<usize> = Vec::new();
    let mut ta: TargetAssignment = Vec::new();
    let mut data_started = false;

    for line in reader.lines() {
        let line = line?;
        let line = line.trim();

        if line.is_empty() {
            continue;
        }

        if let Some(rest) = line.strip_prefix("# n:") {
            num_agents = rest
                .trim()
                .parse()
                .map_err(|_| crate::error::TACTError::Parse {
                    field: "n".to_string(),
                })?;
        } else if let Some(rest) = line.strip_prefix("Start positions:") {
            starts = rest
                .split_whitespace()
                .map(|s| s.parse::<usize>())
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|_| crate::error::TACTError::Parse {
                    field: "starts".to_string(),
                })?;
            data_started = true;
        } else if data_started && !line.starts_with('#') {
            let mut set = HashSet::new();
            for tok in line.split_whitespace() {
                let v: usize = tok.parse().map_err(|_| crate::error::TACTError::Parse {
                    field: "target_assignment".to_string(),
                })?;
                set.insert(v);
            }
            ta.push(set);
        }
    }

    Ok((starts, ta, num_agents))
}

pub fn generate_hotspot(
    graph: &Graph,
    num_agents: usize,
    num_clusters: usize,
    cluster_radius: u32,
    targets_per_cluster: usize,
    avoid_distance: usize,
    random_centers: bool,
    seed: u64,
) -> (Vec<usize>, TargetAssignment) {
    let mut rng = Rng::new(seed);
    let n = graph.num_vertices();
    let in_main = largest_component_mask(graph);

    let valid_positions: Vec<usize> = (0..n).filter(|&v| in_main[v]).collect();

    assert!(
        valid_positions.len() >= num_agents,
        "not enough valid start positions: {} valid, {} agents",
        valid_positions.len(),
        num_agents
    );

    let mut shuffled = valid_positions.clone();
    rng.shuffle(&mut shuffled);
    let starts: Vec<usize> = shuffled.into_iter().take(num_agents).collect();

    let (width, height) = {
        let mut max_x: i64 = 0;
        let mut max_y: i64 = 0;
        for v in 0..n {
            let (x, y) = coord(graph, v);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        ((max_x + 1) as usize, (max_y + 1) as usize)
    };

    let offset: usize = 5;
    let all_corners: [(usize, usize); 4] = [
        (offset, offset),
        (width.saturating_sub(offset + 1), offset),
        (offset, height.saturating_sub(offset + 1)),
        (
            width.saturating_sub(offset + 1),
            height.saturating_sub(offset + 1),
        ),
    ];
    assert!(
        (1..=4).contains(&num_clusters),
        "num_clusters must be in 1..=4 (got {})",
        num_clusters
    );
    let corners_to_use = &all_corners[0..num_clusters];

    let find_vertex_near = |tx: usize, ty: usize| -> usize {
        let mut best: Option<usize> = None;
        let mut best_d: i64 = i64::MAX;
        for &v in &valid_positions {
            let (x, y) = coord(graph, v);
            let d = (x - tx as i64).abs() + (y - ty as i64).abs();
            if d < best_d {
                best_d = d;
                best = Some(v);
            }
        }
        best.expect("no valid vertex near corner")
    };

    let centers: Vec<usize> = if random_centers {
        let mut pool = valid_positions.clone();
        rng.shuffle(&mut pool);
        pool.into_iter().take(num_clusters).collect()
    } else {
        corners_to_use
            .iter()
            .map(|&(x, y)| find_vertex_near(x, y))
            .collect()
    };

    let manhattan = |a: usize, b: usize| -> i64 {
        let (ax, ay) = coord(graph, a);
        let (bx, by) = coord(graph, b);
        (ax - bx).abs() + (ay - by).abs()
    };

    let cluster_targets: Vec<Vec<usize>> = centers
        .iter()
        .map(|&center| {
            (0..n)
                .filter(|&v| {
                    if !in_main[v] || manhattan(v, center) > cluster_radius as i64 {
                        return false;
                    }
                    !starts
                        .iter()
                        .any(|&s| manhattan(v, s) <= avoid_distance as i64)
                })
                .collect()
        })
        .collect();

    let ta: TargetAssignment = (0..num_agents)
        .map(|agent_id| {
            let agent_start = starts[agent_id];

            let mut dist = vec![usize::MAX; n];
            dist[agent_start] = 0;
            let mut queue: VecDeque<usize> = VecDeque::new();
            queue.push_back(agent_start);
            while let Some(u) = queue.pop_front() {
                for w in neighbors(graph, u) {
                    if dist[w] == usize::MAX {
                        dist[w] = dist[u] + 1;
                        queue.push_back(w);
                    }
                }
            }

            let mut set: HashSet<usize> = HashSet::new();
            for candidates in &cluster_targets {
                let mut sampled = candidates.clone();
                rng.shuffle(&mut sampled);
                let take = targets_per_cluster.min(sampled.len());
                for &t in sampled.iter().take(take) {
                    if dist[t] != usize::MAX {
                        set.insert(t);
                    }
                }
            }
            set
        })
        .collect();

    println!(
        "hotspot: mode={} clusters={} centers={:?} radius={} tpa={} avoid={}",
        if random_centers { "random" } else { "corner" },
        num_clusters,
        centers,
        cluster_radius,
        targets_per_cluster,
        avoid_distance
    );

    (starts, ta)
}
