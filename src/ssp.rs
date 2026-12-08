use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use crate::graph::Config;

use crate::rng::{Rng, unit_f64};
use crate::solver::CostMatrix;

const UNMATCHED: usize = usize::MAX;

struct HeapEntry {
    dist: f64,
    tid: usize,
}

impl PartialEq for HeapEntry {
    fn eq(&self, other: &Self) -> bool {
        self.dist == other.dist && self.tid == other.tid
    }
}
impl Eq for HeapEntry {}
impl PartialOrd for HeapEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .dist
            .partial_cmp(&self.dist)
            .unwrap()
            .then(other.tid.cmp(&self.tid))
    }
}

pub struct SspSolver {
    n_agents: usize,
    n_targets: usize,
    idx_to_target: Vec<usize>,

    row_start: Vec<usize>,
    edge_tid: Vec<usize>,
    edge_target: Vec<usize>,
    base_cost: Vec<f64>,
    has_empty_row: bool,

    u: Vec<f64>,
    v: Vec<f64>,

    mate_agent: Vec<usize>,
    mate_target: Vec<usize>,

    pert: Vec<f64>,
    dist: Vec<f64>,
    pred: Vec<usize>,
    done: Vec<bool>,
    touched: Vec<usize>,
    heap: BinaryHeap<HeapEntry>,
}

impl SspSolver {
    pub fn build(cost: &CostMatrix) -> Self {
        let n_agents = cost.len();
        let mut target_to_idx: HashMap<usize, usize> = HashMap::new();
        let mut idx_to_target: Vec<usize> = Vec::new();
        let mut row_start = Vec::with_capacity(n_agents + 1);
        let mut edge_tid = Vec::new();
        let mut edge_target = Vec::new();
        let mut base_cost = Vec::new();
        let mut has_empty_row = false;
        row_start.push(0);
        for row in cost.iter() {
            let mut entries: Vec<(usize, f64)> = row.iter().map(|(&t, &c)| (t, c)).collect();
            entries.sort_unstable_by_key(|&(t, _)| t);
            if entries.is_empty() {
                has_empty_row = true;
            }
            for (t, c) in entries {
                let tid = *target_to_idx.entry(t).or_insert_with(|| {
                    idx_to_target.push(t);
                    idx_to_target.len() - 1
                });
                edge_tid.push(tid);
                edge_target.push(t);
                base_cost.push(c);
            }
            row_start.push(edge_tid.len());
        }
        let n_targets = idx_to_target.len();
        let n_edges = base_cost.len();
        Self {
            n_agents,
            n_targets,
            idx_to_target,
            row_start,
            edge_tid,
            edge_target,
            base_cost,
            has_empty_row,
            u: vec![0.0; n_agents],
            v: vec![0.0; n_targets],
            mate_agent: vec![UNMATCHED; n_agents],
            mate_target: vec![UNMATCHED; n_targets],
            pert: vec![0.0; n_edges],
            dist: vec![f64::INFINITY; n_targets],
            pred: vec![UNMATCHED; n_targets],
            done: vec![false; n_targets],
            touched: Vec::with_capacity(n_targets),
            heap: BinaryHeap::with_capacity(n_targets),
        }
    }

    pub fn sync_costs(&mut self, cost: &CostMatrix) -> bool {
        if cost.len() != self.n_agents {
            return false;
        }
        for a in 0..self.n_agents {
            let s = self.row_start[a];
            let e = self.row_start[a + 1];
            if cost[a].len() != e - s {
                return false;
            }
            for i in s..e {
                match cost[a].get(&self.edge_target[i]) {
                    Some(&c) => self.base_cost[i] = c,
                    None => return false,
                }
            }
        }
        true
    }

    pub fn perturb_into(&mut self, sigma: f64, seed: u64) {
        let mut rng = Rng::new(seed);
        for i in 0..self.base_cost.len() {
            self.pert[i] = self.base_cost[i] + sigma * unit_f64(&mut rng);
        }
    }

    fn reduced(&self, edge: usize, a: usize) -> f64 {
        (self.pert[edge] - self.u[a] - self.v[self.edge_tid[edge]]).max(0.0)
    }

    pub fn solve(&mut self) -> Option<(Config, f64)> {
        if self.n_agents == 0 {
            return Some((Vec::new(), 0.0));
        }
        if self.has_empty_row || self.n_targets < self.n_agents {
            return None;
        }

        for a in 0..self.n_agents {
            let mut rmin = f64::INFINITY;
            for i in self.row_start[a]..self.row_start[a + 1] {
                let r = self.pert[i] - self.u[a] - self.v[self.edge_tid[i]];
                rmin = rmin.min(r);
            }
            if rmin < 0.0 {
                self.u[a] += rmin;
            }
        }

        self.mate_agent.fill(UNMATCHED);
        self.mate_target.fill(UNMATCHED);

        let v_sink = self.v.iter().copied().fold(0.0f64, f64::min);

        for a0 in 0..self.n_agents {
            if self.mate_agent[a0] == UNMATCHED && !self.augment(a0, v_sink) {
                return None;
            }
        }

        let mut goals = Vec::with_capacity(self.n_agents);
        let mut total = 0.0;
        for a in 0..self.n_agents {
            let tid = self.mate_agent[a];
            goals.push(self.idx_to_target[tid]);
            for i in self.row_start[a]..self.row_start[a + 1] {
                if self.edge_tid[i] == tid {
                    total += self.pert[i];
                    break;
                }
            }
        }
        Some((goals, total))
    }

    fn augment(&mut self, a0: usize, v_sink: f64) -> bool {
        self.touched.clear();
        self.heap.clear();

        for i in self.row_start[a0]..self.row_start[a0 + 1] {
            let tid = self.edge_tid[i];
            let r = self.reduced(i, a0);
            if r < self.dist[tid] {
                if self.dist[tid] == f64::INFINITY {
                    self.touched.push(tid);
                }
                self.dist[tid] = r;
                self.pred[tid] = a0;
                self.heap.push(HeapEntry { dist: r, tid });
            }
        }

        let mut free_tid = UNMATCHED;
        let mut delta = f64::INFINITY;
        while let Some(HeapEntry { dist: d, tid }) = self.heap.pop() {
            if d >= delta {
                break;
            }
            if self.done[tid] {
                continue;
            }
            self.done[tid] = true;
            if self.mate_target[tid] == UNMATCHED {
                let sink_d = d + (self.v[tid] - v_sink);
                if sink_d < delta {
                    delta = sink_d;
                    free_tid = tid;
                }
                continue;
            }
            let a = self.mate_target[tid];
            for i in self.row_start[a]..self.row_start[a + 1] {
                let t2 = self.edge_tid[i];
                if self.done[t2] {
                    continue;
                }
                let nd = d + self.reduced(i, a);
                if nd < self.dist[t2] {
                    if self.dist[t2] == f64::INFINITY {
                        self.touched.push(t2);
                    }
                    self.dist[t2] = nd;
                    self.pred[t2] = a;
                    self.heap.push(HeapEntry { dist: nd, tid: t2 });
                }
            }
        }

        let found = free_tid != UNMATCHED;
        if found {
            self.u[a0] += delta;
            for k in 0..self.touched.len() {
                let tid = self.touched[k];
                if !self.done[tid] || self.dist[tid] >= delta {
                    continue;
                }
                self.v[tid] += self.dist[tid] - delta;
                let mate = self.mate_target[tid];
                if mate != UNMATCHED {
                    self.u[mate] += delta - self.dist[tid];
                }
            }

            let mut tid = free_tid;
            loop {
                let a = self.pred[tid];
                let next = self.mate_agent[a];
                self.mate_agent[a] = tid;
                self.mate_target[tid] = a;
                if a == a0 {
                    break;
                }
                tid = next;
            }
        }

        for &tid in &self.touched {
            self.dist[tid] = f64::INFINITY;
            self.pred[tid] = UNMATCHED;
            self.done[tid] = false;
        }
        found
    }
}

pub fn linear_sum_assignment(cost: &CostMatrix) -> Option<(Config, f64)> {
    let mut s = SspSolver::build(cost);
    s.perturb_into(0.0, 0);
    s.solve()
}
