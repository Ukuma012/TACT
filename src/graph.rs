//! Thin adapter over `mapf_rs::base::Graph`. TACT keeps vertex ids as plain
//! `usize` (row-major index among free cells, the numbering shared by mapf-rs
//! and LaCAM3), and converts to `VertexId` only at the mapf-rs boundary.

pub use mapf_rs::base::{Graph, VertexId};

/// `config[agent] = vertex id`
pub type Config = Vec<usize>;

pub fn vertex_id(v: usize) -> VertexId {
    VertexId(v as u32)
}

pub fn neighbors(graph: &Graph, v: usize) -> impl Iterator<Item = usize> + '_ {
    graph.neighbors(vertex_id(v)).iter().map(|w| w.index())
}

/// `(x, y)` of a vertex.
pub fn coord(graph: &Graph, v: usize) -> (i64, i64) {
    let (x, y) = graph.coord(vertex_id(v));
    (x as i64, y as i64)
}
