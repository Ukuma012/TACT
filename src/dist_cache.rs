use core::panic;
use std::collections::{HashMap, VecDeque};

use crate::graph::{Graph, neighbors};

pub struct DistCache<'a> {
    graph: &'a Graph,
    cache: HashMap<usize, (VecDeque<usize>, Vec<usize>)>,
    n: usize,
}

impl<'a> DistCache<'a> {
    pub fn new(graph: &'a Graph) -> Self {
        Self {
            graph,
            cache: HashMap::new(),
            n: graph.num_vertices(),
        }
    }

    pub fn get(&mut self, from: usize, goal: usize) -> usize {
        let n = self.n;
        let entry = self.cache.entry(goal).or_insert_with(|| {
            let mut distances = vec![usize::MAX; n];
            distances[goal] = 0;
            let mut queue = VecDeque::new();
            queue.push_back(goal);
            (queue, distances)
        });
        let (queue, distances) = entry;

        if distances[from] != usize::MAX {
            return distances[from];
        }

        while let Some(u) = queue.pop_front() {
            let du = distances[u];
            for v in neighbors(self.graph, u) {
                if distances[v] == usize::MAX {
                    distances[v] = du + 1;
                    queue.push_back(v);
                    if v == from {
                        queue.push_front(u);
                        return du + 1;
                    }
                }
            }
        }

        panic!("DistCache: vertex {} unreachable from goal {}", from, goal);
    }
}
