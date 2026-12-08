use std::collections::HashSet;
use std::time::Instant;

use crate::graph::Config;

use crate::{
    hungarian::kuhn_munkres_min,
    rng::{Rng, sample},
    instance::Instance,
    instance::Instance as TAPFInstance,
    solver::{
        CostMatrix, IterativeResult, Solution, TracePoint, final_path_optimization,
        initialize_cost_matrix, per_agent_soc,
        per_agent_sol, solve_lacam,
    },
};

pub struct DbsParams {
    pub num_pickup_agents: usize,
    pub num_hungarian_candidates: usize,
    pub num_top_candidates: usize,
}

impl Default for DbsParams {
    fn default() -> Self {
        Self {
            num_pickup_agents: 3,
            num_hungarian_candidates: 10,
            num_top_candidates: 10,
        }
    }
}

const MAX_CONSECUTIVE_FAILURES: usize = 5;

pub fn solve_dbs_hungarian(
    inst: &Instance,
    time_limit_sec: f64,
    seed: u64,
    params: &DbsParams,
    eval_budget_sec: f64,
    dist_init: Option<bool>,
) -> IterativeResult {
    let parallel_dist_init = dist_init.unwrap_or(true);

    // The clock starts before any solver work: the initial cost matrix and
    // the first assignment are charged to the time limit like everything else.
    let t_start = Instant::now();

    let mut cache = crate::dist_cache::DistCache::new(&inst.graph);
    let cost = initialize_cost_matrix(&mut cache, &inst.starts, &inst.target_assignment);

    let t_assign = Instant::now();
    let init_lsa = crate::ssp::linear_sum_assignment(&cost);
    let init_assign_ms = t_assign.elapsed().as_secs_f64() * 1000.0;
    let lb = init_lsa.as_ref().map(|(_, v)| *v).unwrap_or(0.0);
    let init_goals = init_lsa.map(|(g, _)| g);

    let ideal: Vec<f64> = cost
        .iter()
        .map(|m| m.values().fold(f64::INFINITY, |a, &b| a.min(b)))
        .collect();

    let mut best_soc: usize = usize::MAX;
    let mut best_sol: usize = usize::MAX;
    let mut init_sol: usize = usize::MAX;
    let mut best_goals: Option<Config> = None;
    let mut best_solution: Option<Solution> = None;
    let mut sol_trace: Vec<TracePoint> = Vec::new();
    let mut iteration: u64 = 0;
    let mut assign_ms_total: f64 = 0.0;
    let mut lacam_ms_total: f64 = 0.0;
    let mut eval_count: u64 = 0;

    let evaluate = |goals: Config| -> Option<(Config, Vec<usize>, usize, usize, Solution)> {
        let remaining = (time_limit_sec - t_start.elapsed().as_secs_f64()).max(0.0);
        let budget = if eval_budget_sec > 0.0 {
            remaining.min(eval_budget_sec)
        } else {
            remaining
        };
        let result = solve_lacam(inst, &goals, budget as f32, seed, parallel_dist_init);
        result.map(|solution| {
            let per_sol = per_agent_sol(&solution, &goals);
            let per_soc = per_agent_soc(&solution, &goals);
            let sol = per_sol.iter().sum();
            let soc = per_soc.iter().sum();
            let observed = per_soc;
            (goals, observed, soc, sol, solution)
        })
    };

    let finish = |best_soc,
                  best_sol,
                  best_goals,
                  best_solution,
                  iteration,
                  init_sol,
                  sol_trace,
                  assign_ms_total: f64,
                  lacam_ms_total: f64,
                  eval_count: u64| IterativeResult {
        best_soc,
        best_sol,
        best_goals,
        best_solution,
        evals: eval_count,
        iterations: iteration,
        comp_time_ms: t_start.elapsed().as_secs_f64() * 1000.0,
        lb,
        init_sol,
        before_opt: best_sol,
        final_sol: None,
        assign_ms_mean: if eval_count > 0 {
            assign_ms_total / eval_count as f64
        } else {
            0.0
        },
        lacam_ms_mean: if eval_count > 0 {
            lacam_ms_total / eval_count as f64
        } else {
            0.0
        },
        sol_trace,
        init_cost_matrix: cost.clone(),
        final_cost_matrix: cost.clone(),
        best_cost_matrix: None,
        failed_evals: 0,
        matrix_trace: None,
    };

    let mut rng = Rng::new(seed);
    let mut failed_attempts: HashSet<(usize, usize)> = HashSet::new();

    let initial = match init_goals {
        Some(g) => {
            let t_lacam = Instant::now();
            let r = evaluate(g);
            let init_lacam_ms = t_lacam.elapsed().as_secs_f64() * 1000.0;
            if r.is_some() {
                assign_ms_total += init_assign_ms;
                lacam_ms_total += init_lacam_ms;
                eval_count += 1;
            }
            r
        }
        None => None,
    };
    let (mut current_goals, mut current_observed) = match initial {
        Some((goals, observed, soc, sol, solution)) => {
            best_soc = soc;
            best_sol = sol;
            init_sol = sol;
            best_goals = Some(goals.clone());
            best_solution = Some(solution);
            sol_trace.push((
                0u8,
                iteration,
                eval_count,
                t_start.elapsed().as_secs_f64() * 1000.0,
                best_sol,
                best_soc,
            ));
            (goals, observed)
        }
        None => {
            return finish(
                best_soc,
                best_sol,
                best_goals,
                best_solution,
                iteration,
                init_sol,
                sol_trace,
                assign_ms_total,
                lacam_ms_total,
                eval_count,
            );
        }
    };

    let mut consecutive_failures = 0;

    while t_start.elapsed().as_secs_f64() < time_limit_sec {
        let mut agent_weights: Vec<(usize, f64)> = current_observed
            .iter()
            .enumerate()
            .map(|(a, &c)| (a, c as f64 - ideal[a]))
            .collect();
        agent_weights.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        let mut candidate_goals = current_goals.clone();
        let t_assign = Instant::now();
        let reassign_result = reassign_targets_hungarian(
            &cost,
            &mut candidate_goals,
            &agent_weights,
            &failed_attempts,
            params,
            &mut rng,
        );
        let cand_assign_ms = t_assign.elapsed().as_secs_f64() * 1000.0;
        let target_agents = match reassign_result {
            Some(agents) => agents,
            None => {
                consecutive_failures += 1;
                if consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                    failed_attempts.clear();
                    consecutive_failures = 0;
                }
                continue;
            }
        };

        let t_lacam = Instant::now();
        let evaluated = evaluate(candidate_goals);
        let cand_lacam_ms = t_lacam.elapsed().as_secs_f64() * 1000.0;
        let Some((goals, observed, soc, sol, solution)) = evaluated else {
            continue;
        };
        assign_ms_total += cand_assign_ms;
        lacam_ms_total += cand_lacam_ms;
        eval_count += 1;
        iteration += 1;

        current_goals = goals;
        current_observed = observed;

        let improved = soc < best_soc;
        if improved {
            best_goals = Some(current_goals.clone());
            best_solution = Some(solution);
            sol_trace.push((
                0u8,
                iteration,
                eval_count,
                t_start.elapsed().as_secs_f64() * 1000.0,
                sol,
                soc,
            ));
            consecutive_failures = 0;
        } else {
            for &a in &target_agents {
                failed_attempts.insert((a, current_goals[a]));
            }
        }
        if sol < best_sol {
            best_sol = sol;
        }
        if soc < best_soc {
            best_soc = soc;
        }
    }

    finish(
        best_soc,
        best_sol,
        best_goals,
        best_solution,
        iteration,
        init_sol,
        sol_trace,
        assign_ms_total,
        lacam_ms_total,
        eval_count,
    )
}

fn reassign_targets_hungarian(
    cost: &CostMatrix,
    goals: &mut Config,
    agent_weights: &[(usize, f64)],
    failed_attempts: &HashSet<(usize, usize)>,
    params: &DbsParams,
    rng: &mut Rng,
) -> Option<Vec<usize>> {
    let top_agents: Vec<usize> = agent_weights
        .iter()
        .take(params.num_top_candidates)
        .map(|(a, _)| *a)
        .collect();
    if top_agents.is_empty() {
        return None;
    }

    let target_agents: Vec<usize> = sample(rng, &top_agents, params.num_pickup_agents);
    if target_agents.is_empty() {
        return None;
    }

    let mut candidate_goals: Vec<usize> = Vec::new();
    for &a in &target_agents {
        if !candidate_goals.contains(&goals[a]) {
            candidate_goals.push(goals[a]);
        }
    }

    let target_agents_set: HashSet<usize> = target_agents.iter().cloned().collect();
    let non_target_used_goals: HashSet<usize> = goals
        .iter()
        .enumerate()
        .filter(|(a, _)| !target_agents_set.contains(a))
        .map(|(_, &g)| g)
        .collect();

    let mut feasible_goals: Vec<usize> = target_agents
        .iter()
        .flat_map(|&a| cost[a].keys().copied())
        .collect();
    feasible_goals.sort_unstable();
    feasible_goals.dedup();
    for goal_id in feasible_goals {
        if candidate_goals.len() >= params.num_hungarian_candidates {
            break;
        }
        if !non_target_used_goals.contains(&goal_id) && !candidate_goals.contains(&goal_id) {
            candidate_goals.push(goal_id);
        }
    }

    if candidate_goals.is_empty() {
        return None;
    }

    let (cost_matrix, column_to_goal_id) = create_cost_matrix_for_subproblem(
        cost,
        &target_agents,
        &candidate_goals,
        failed_attempts,
        rng,
    );

    let (_total_cost, assignment) = kuhn_munkres_min(&cost_matrix);

    for (i, &a) in target_agents.iter().enumerate() {
        let new_goal_id = column_to_goal_id[assignment[i]];
        if !cost[a].contains_key(&new_goal_id) {
            return None;
        }
        goals[a] = new_goal_id;
    }

    Some(target_agents)
}

fn create_cost_matrix_for_subproblem(
    cost: &CostMatrix,
    sub_agents: &[usize],
    candidate_goals: &[usize],
    failed_attempts: &HashSet<(usize, usize)>,
    rng: &mut Rng,
) -> (Vec<Vec<i64>>, Vec<usize>) {
    let scale_factor = 1000.0;

    let mut shuffled_goals = candidate_goals.to_vec();
    rng.shuffle(&mut shuffled_goals);
    let column_to_goal_id = shuffled_goals.clone();

    let mut max_finite_cost: f64 = 0.0;
    for &a in sub_agents {
        for &g in &shuffled_goals {
            if let Some(&c) = cost[a].get(&g) {
                max_finite_cost = max_finite_cost.max(c);
            }
        }
    }
    let large_cost = (max_finite_cost + 1.0) * (sub_agents.len() + shuffled_goals.len()) as f64;

    let matrix_data: Vec<Vec<i64>> = sub_agents
        .iter()
        .map(|&a| {
            shuffled_goals
                .iter()
                .map(|&g| {
                    let c = if failed_attempts.contains(&(a, g)) {
                        large_cost
                    } else {
                        cost[a].get(&g).copied().unwrap_or(large_cost)
                    };
                    (c * scale_factor) as i64
                })
                .collect()
        })
        .collect();

    (matrix_data, column_to_goal_id)
}

pub fn solve_dbs_hungarian_then_lacam3(
    inst: &TAPFInstance,
    time_limit_sec: f64,
    revise_sec: f64,
    seed: u64,
    params: &DbsParams,
) -> IterativeResult {
    let t_start = Instant::now();
    let r = solve_dbs_hungarian(
        inst,
        revise_sec.min(time_limit_sec).max(0.0),
        seed,
        params,
        0.0,
        None,
    );
    final_path_optimization(inst, r, time_limit_sec, t_start, seed)
}
