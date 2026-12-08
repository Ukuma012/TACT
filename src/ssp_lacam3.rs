use std::time::Instant;

use crate::graph::Config;

use crate::dist_cache::DistCache;
use crate::instance::Instance as TAPFInstance;
use crate::solver::{
    IterativeResult, Solution, infeasible_result, initialize_cost_matrix, lacam3_anytime,
    per_agent_sol, per_agent_soc, shift_trace_time, solve_lacam,
};

fn lacam0_init_sol(
    inst: &TAPFInstance,
    goals: &Config,
    budget_sec: f64,
    seed: u64,
) -> (usize, usize, Option<Solution>) {
    match solve_lacam(inst, goals, budget_sec.max(0.0) as f32, seed, true) {
        Some(s) => (
            per_agent_sol(&s, goals).iter().sum(),
            per_agent_soc(&s, goals).iter().sum(),
            Some(s),
        ),
        None => (usize::MAX, usize::MAX, None),
    }
}

pub fn solve_ssp_then_lacam3(
    inst: &TAPFInstance,
    time_limit_sec: f64,
    seed: u64,
) -> IterativeResult {
    let t_start = Instant::now();

    let mut cache = DistCache::new(&inst.graph);
    let cost = initialize_cost_matrix(&mut cache, &inst.starts, &inst.target_assignment);

    let (goals, lb) = match crate::ssp::linear_sum_assignment(&cost) {
        Some((g, v)) => (g, v),
        None => {
            let comp = t_start.elapsed().as_secs_f64() * 1000.0;
            return infeasible_result(&cost, 0.0, comp, comp);
        }
    };
    let assign_ms = t_start.elapsed().as_secs_f64() * 1000.0;

    let remaining = (time_limit_sec - t_start.elapsed().as_secs_f64()).max(0.0);
    let (init_sol, init_soc, init_solution) = lacam0_init_sol(inst, &goals, remaining, seed);

    let path_opt_start_ms = t_start.elapsed().as_secs_f64() * 1000.0;
    let remaining = (time_limit_sec - t_start.elapsed().as_secs_f64()).max(0.0);

    let mut best_sol = init_sol;
    let mut best_soc = init_soc;
    let mut best_solution = init_solution;
    let mut final_sol = None;
    let mut lacam_ms = 0.0;
    let mut sol_trace = Vec::new();
    if let Some(o) = lacam3_anytime(inst, &goals, remaining, seed, true) {
        final_sol = Some(o.best_sol);
        lacam_ms = o.lacam_ms;
        sol_trace = shift_trace_time(o.sol_trace, path_opt_start_ms);
        if o.best_sol < best_sol {
            best_sol = o.best_sol;
            best_soc = o.best_soc;
            best_solution = Some(o.solution);
        }
    }

    IterativeResult {
        best_soc,
        best_sol,
        best_goals: Some(goals),
        best_solution,
        evals: 1,
        iterations: 1,
        comp_time_ms: t_start.elapsed().as_secs_f64() * 1000.0,
        lb,
        init_sol,
        before_opt: init_sol,
        final_sol,
        assign_ms_mean: assign_ms,
        lacam_ms_mean: lacam_ms,
        sol_trace,
        init_cost_matrix: cost.clone(),
        final_cost_matrix: cost,
        best_cost_matrix: None,
        failed_evals: 0,
        matrix_trace: None,
    }
}
