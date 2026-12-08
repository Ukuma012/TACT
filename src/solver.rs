use std::collections::HashMap;
use std::time::Instant;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use lacam3_rust_wrapper::{
    LacamDeadline, LacamGraph, LacamInstance, configure_planner_via_ffi_defaults,
    convert_solution_ref, set_flg_star, solve_with_log,
};

use mapf_rs::algorithms::lacam::{self, DistInit};
use mapf_rs::base::{Deadline, Instance as MapfInstance};

use crate::{
    dist_cache::DistCache,
    graph::{Config, vertex_id},
    instance::Instance as TAPFInstance,
    ta_matrix::TargetAssignment,
};

static SINGLE_THREADED: AtomicBool = AtomicBool::new(false);

/// Process-wide switch (`--sequential`): when set, the solvers stay on the
/// calling thread, i.e. TACT evaluates its P candidates one after another and
/// LaCAM builds its distance table lazily.
pub fn set_single_threaded(on: bool) {
    SINGLE_THREADED.store(on, Ordering::Relaxed);
}

pub fn single_threaded() -> bool {
    SINGLE_THREADED.load(Ordering::Relaxed)
}

pub type CostMatrix = Vec<HashMap<usize, f64>>;

pub type Solution = Vec<Config>;

pub fn initialize_cost_matrix(
    cache: &mut DistCache,
    starts: &[usize],
    ta: &TargetAssignment,
) -> CostMatrix {
    starts
        .iter()
        .zip(ta.iter())
        .map(|(&s, targets)| {
            targets
                .iter()
                .map(|&t| {
                    let d = cache.get(s, t);
                    (t, d as f64)
                })
                .collect()
        })
        .collect()
}

pub fn sigma_annealing(start: f64, end: f64, frac: f64) -> f64 {
    debug_assert!(
        !(start > 0.0 && end == 0.0),
        "sigma annealing with end=0 collapses sigma to 0"
    );

    if end < 0.0 {
        return start;
    }
    let f = frac.clamp(0.0, 1.0);
    start * (end / start).powf(f)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Objective {
    Sol,
    Soc,
}

pub struct Evaluated {
    pub goals: Config,
    pub observed: Vec<usize>,
    pub soc: usize,
    pub sol: usize,
    pub solution: Solution,
}

pub struct Observation {
    pub goals: Config,
    pub observed: Vec<usize>,
}

pub fn update_matrix(
    cost: &mut CostMatrix,
    observations: &[Observation],
    alpha: f64,
) -> Vec<(usize, usize, f64, f64, f64)> {
    let mut acc: Vec<HashMap<usize, (f64, u32)>> = vec![HashMap::new(); cost.len()];
    for Observation { goals, observed } in observations {
        for a in 0..goals.len() {
            let t = goals[a];
            let c = observed[a] as f64;
            let e = acc[a].entry(t).or_insert((0.0, 0));
            e.0 += c;
            e.1 += 1;
        }
    }

    let mut applied = Vec::new();
    for (a, row) in acc.iter().enumerate() {
        for (&t, &(sum, count)) in row {
            let mean = sum / count as f64;
            let entry = cost[a].entry(t).or_insert(mean);
            let before = *entry;
            *entry = (1.0 - alpha) * (*entry) + alpha * mean;
            applied.push((a, t, mean, before, *entry));
        }
    }
    applied
}

pub fn per_agent_soc(solution: &[Vec<usize>], goals: &[usize]) -> Vec<usize> {
    let num_agents = goals.len();
    if solution.is_empty() {
        return vec![0; num_agents];
    }
    let makespan = solution.len() - 1;
    (0..num_agents)
        .map(|i| {
            let mut arrival = 0;
            for t in 0..=makespan {
                if solution[t][i] != goals[i] {
                    arrival = t + 1;
                }
            }
            arrival
        })
        .collect()
}

pub fn per_agent_sol(solution: &[Vec<usize>], goals: &[usize]) -> Vec<usize> {
    let num_agents = goals.len();
    if solution.len() < 2 {
        return vec![0; num_agents];
    }
    let makespan = solution.len() - 1;
    (0..num_agents)
        .map(|i| {
            let g = goals[i];
            let mut away = 0;
            for t in 1..=makespan {
                if solution[t - 1][i] != g || solution[t][i] != g {
                    away += 1;
                }
            }
            away
        })
        .collect()
}

pub fn solve_lacam(
    instance: &TAPFInstance,
    assignment: &Config,
    time_limit_sec: f32,
    seed: u64,
    parallel_dist_init: bool,
) -> Option<Solution> {
    let to_ids = |c: &[usize]| c.iter().map(|&v| vertex_id(v)).collect();
    let mapf_instance = MapfInstance::new(
        Arc::clone(&instance.graph),
        to_ids(&instance.starts),
        to_ids(assignment),
    )
    .ok()?;
    let deadline = Deadline::from_secs_f32(time_limit_sec.max(0.0));
    let options = lacam::Options {
        star: false,
        dist_init: if parallel_dist_init && !single_threaded() {
            DistInit::Parallel
        } else {
            DistInit::Lazy
        },
    };
    let solution = lacam::solve_with(&mapf_instance, seed, &deadline, &options)?;
    Some(
        solution
            .configs()
            .iter()
            .map(|config| config.iter().map(|v| v.index()).collect())
            .collect(),
    )
}

pub type TracePoint = (u8, u64, u64, f64, usize, usize);

#[derive(Default, Debug, Clone)]
pub struct MatrixTrace {
    pub sigmas: Vec<(u64, f64)>,
    pub updates: Vec<(u64, usize, usize, f64, f64, f64)>,
    pub assigns: Vec<(u64, usize, usize, usize, bool, Config)>,
    pub solutions: Vec<(u64, Solution)>,
}

pub(crate) struct Lacam3Anytime {
    pub(crate) best_sol: usize,
    pub(crate) best_soc: usize,
    pub(crate) solution: Solution,
    pub(crate) sol_trace: Vec<TracePoint>,
    pub(crate) lacam_ms: f64,
}

pub(crate) fn lacam3_anytime(
    inst: &TAPFInstance,
    goals: &Config,
    time_budget_sec: f64,
    seed: u64,
    star: bool,
) -> Option<Lacam3Anytime> {
    let t0 = Instant::now();
    let lacam_graph = LacamGraph::new(&inst.map_filename).ok()?;
    let starts_i32: Vec<i32> = inst.starts.iter().map(|&x| x as i32).collect();
    let goals_i32: Vec<i32> = goals.iter().map(|&x| x as i32).collect();
    let lacam_instance = LacamInstance::new(&lacam_graph, &starts_i32, &goals_i32).ok()?;

    configure_planner_via_ffi_defaults();

    set_flg_star(star);
    let deadline = LacamDeadline::new(time_budget_sec.max(0.0)).ok()?;
    let log = solve_with_log(lacam_instance, 0, &deadline, seed as i32).ok()?;

    let solution: Vec<Vec<usize>> = convert_solution_ref(log.solution())
        .ok()?
        .iter()
        .map(|cfg| cfg.iter().map(|v| v.unwrap()).collect())
        .collect();

    if solution.is_empty() {
        return None;
    }
    let best_soc: usize = per_agent_soc(&solution, goals).iter().sum();
    let best_sol: usize = per_agent_sol(&solution, goals).iter().sum();

    let sol_trace: Vec<TracePoint> = log
        .improvements
        .iter()
        .enumerate()
        .map(|(i, &(t_ms, soc, sol))| {
            (
                1u8,
                0u64,
                (i + 1) as u64,
                t_ms as f64,
                sol.max(0) as usize,
                soc.max(0) as usize,
            )
        })
        .collect();

    Some(Lacam3Anytime {
        best_sol,
        best_soc,
        solution,
        sol_trace,
        lacam_ms: t0.elapsed().as_secs_f64() * 1000.0,
    })
}

pub(crate) fn infeasible_result(
    cost: &CostMatrix,
    lb: f64,
    comp_time_ms: f64,
    assign_ms: f64,
) -> IterativeResult {
    IterativeResult {
        best_soc: usize::MAX,
        best_sol: usize::MAX,
        best_goals: None,
        best_solution: None,
        evals: 0,
        iterations: 0,
        comp_time_ms,
        lb,
        init_sol: usize::MAX,
        before_opt: usize::MAX,
        final_sol: None,
        assign_ms_mean: assign_ms,
        lacam_ms_mean: 0.0,
        sol_trace: Vec::new(),
        init_cost_matrix: cost.clone(),
        final_cost_matrix: cost.clone(),
        best_cost_matrix: None,
        failed_evals: 0,
        matrix_trace: None,
    }
}

pub(crate) fn shift_trace_time(trace: Vec<TracePoint>, offset_ms: f64) -> Vec<TracePoint> {
    trace
        .into_iter()
        .map(|(phase, iteration, ec, ms, sol, soc)| {
            (phase, iteration, ec, ms + offset_ms, sol, soc)
        })
        .collect()
}

pub(crate) fn final_path_optimization(
    inst: &TAPFInstance,
    mut r: IterativeResult,
    time_limit_sec: f64,
    t_start: Instant,
    seed: u64,
) -> IterativeResult {
    let goals = match r.best_goals.clone() {
        Some(g) => g,
        None => return r,
    };
    r.before_opt = r.best_sol;
    let revision_elapsed_ms = t_start.elapsed().as_secs_f64() * 1000.0;
    let remaining = (time_limit_sec - t_start.elapsed().as_secs_f64()).max(0.0);
    if let Some(o) = lacam3_anytime(inst, &goals, remaining, seed, true) {
        r.final_sol = Some(o.best_sol);
        r.sol_trace
            .extend(shift_trace_time(o.sol_trace, revision_elapsed_ms));
        r.comp_time_ms = t_start.elapsed().as_secs_f64() * 1000.0;
        if o.best_sol < r.best_sol {
            r.best_sol = o.best_sol;
            r.best_soc = o.best_soc;
            r.best_solution = Some(o.solution);
        }
    }
    r
}

#[derive(Debug, Clone)]
pub struct IterativeResult {
    pub best_soc: usize,
    pub best_sol: usize,
    pub best_goals: Option<Config>,
    pub best_solution: Option<Solution>,
    pub evals: u64,
    pub iterations: u64,
    pub comp_time_ms: f64,
    pub lb: f64,
    pub init_sol: usize,
    pub before_opt: usize,
    pub final_sol: Option<usize>,
    pub assign_ms_mean: f64,
    pub lacam_ms_mean: f64,
    pub sol_trace: Vec<TracePoint>,
    pub init_cost_matrix: CostMatrix,
    pub final_cost_matrix: CostMatrix,
    pub best_cost_matrix: Option<CostMatrix>,
    pub failed_evals: u64,
    pub matrix_trace: Option<MatrixTrace>,
}
