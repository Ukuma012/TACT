use std::sync::Arc;

use crate::graph::{Config, Graph};

use crate::ta_matrix;
use crate::ta_matrix::TargetAssignment;

#[derive(Debug, Clone)]
pub struct Instance {
    pub graph: Arc<Graph>,
    pub starts: Config,
    pub num_agents: usize,
    pub target_assignment: TargetAssignment,
    pub map_filename: String,
}

impl Instance {
    pub fn new(matrix: &str, map: &str) -> crate::error::Result<Self> {
        let graph = Arc::new(Graph::from_movingai_file(map)?);
        let (starts, target_assignment, num_agents) = ta_matrix::from_file(matrix)?;

        Ok(Self {
            graph,
            starts,
            num_agents,
            target_assignment,
            map_filename: map.to_string(),
        })
    }
}
