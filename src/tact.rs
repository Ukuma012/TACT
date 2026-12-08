//! TACT (Algorithm 1 of the paper): repeatedly perturb the travel cost
//! estimates, compute a target assignment on them, plan it with a fast MAPF
//! solver, and feed the observed travel costs back into the estimates.
//!
//! Correspondence to Algorithm 1:
//!
//!   line 1    InitCost                  -> solver::initialize_cost_matrix
//!   line 2    while not interrupted     -> the main loop of solve_tact
//!   line 3    for k = 1..P in parallel  -> the scoped-thread batch over lsa_solvers
//!   line 4    C' = C + sigma * E        -> ssp::SspSolver::perturb_into
//!   line 5    LinearSumAssignment(C')   -> ssp::SspSolver::solve
//!   lines 6-7 SolveMAPF + GetCost       -> the evaluate closure (solver::solve_lacam)
//!   lines 8-10 best-solution tracking   -> the improvement bookkeeping in the loop
//!   line 11   UpdateMatrix, Eq. (1)     -> solver::update_matrix
//!   line 12   SolveNearOptimalMAPF      -> solver::final_path_optimization,
//!             (optional)                   used by solve_tact_then_lacam3
//!
//! Sigma annealing                       -> solver::sigma_annealing
//! Ablation study: solve_final_cost_matrix (Fig. 13, one-shot assignment on the final matrix) and matrix_lacam3_compare (Fig. 1, initial vs calibrated matrix under the same planner budget).

use std::time::Instant;

use crate::graph::Config;

use crate::dist_cache::DistCache;
use crate::instance::Instance as TAPFInstance;
use crate::solver::{
    CostMatrix, Evaluated, IterativeResult, MatrixTrace, Objective, Observation, Solution,
    TracePoint,
    final_path_optimization, initialize_cost_matrix, lacam3_anytime, per_agent_sol,
    per_agent_soc, sigma_annealing, single_threaded, solve_lacam, update_matrix,
};
use crate::ssp::SspSolver;

#[derive(Debug, Clone, Copy)]
pub struct TactParams {
    pub alpha: f64,
    pub sigma: f64,
    pub sigma_end: f64,
    pub num_parallel: u64,
    pub objective: Objective,
}

#[derive(Debug, Clone, Copy)]
pub struct TactOptions {
    pub eval_budget_sec: f64,
    pub max_iterations: u64,
    pub dist_init: Option<bool>,
    pub collect_matrix_trace: bool,
}

impl Default for TactOptions {
    fn default() -> Self {
        Self {
            eval_budget_sec: 0.0,
            max_iterations: 0,
            dist_init: None,
            collect_matrix_trace: false,
        }
    }
}

/// Alg. 1 (TACT): repeat perturb the estimates, compute a target
/// assignment, pathfinding, feed the observed travel costs back
/// until the budget runs out.
pub fn solve_tact(
    inst: &TAPFInstance,
    time_limit_sec: f64,
    seed: u64,
    params: &TactParams,
    opts: &TactOptions,
) -> IterativeResult {
    let &TactParams {
        alpha,
        sigma,
        sigma_end,
        num_parallel,
        objective,
    } = params;
    let &TactOptions {
        eval_budget_sec,
        max_iterations,
        dist_init,
        collect_matrix_trace,
    } = opts;

    let feedback_enabled = alpha > 0.0;
    let mut mtrace: Option<MatrixTrace> = collect_matrix_trace.then(MatrixTrace::default);
    let num_parallel = num_parallel.max(1);

    let parallel_dist_init = dist_init.unwrap_or(num_parallel == 1);

    // The clock starts before any solver work: the initial cost matrix and
    // the first assignment are charged to the time limit like everything else.
    let t_start = Instant::now();

    // Alg. 1, line 1
    let mut cache = DistCache::new(&inst.graph);
    let mut cost = initialize_cost_matrix(&mut cache, &inst.starts, &inst.target_assignment);

    let init_cost_matrix = cost.clone();

    let t_assign = Instant::now();
    let init_lsa = crate::ssp::linear_sum_assignment(&cost);
    let init_assign_ms = t_assign.elapsed().as_secs_f64() * 1000.0;
    let lb = init_lsa.as_ref().map(|(_, v)| *v).unwrap_or(0.0);
    let init_goals = init_lsa.map(|(g, _)| g);

    let mut lsa_solvers: Vec<SspSolver> =
        (0..num_parallel).map(|_| SspSolver::build(&cost)).collect();

    let mut best_soc: usize = usize::MAX;
    let mut best_sol: usize = usize::MAX;
    let mut init_sol: usize = usize::MAX;
    let mut best_goals: Option<Config> = None;
    let mut best_cost_matrix: Option<CostMatrix> = None;
    let mut best_solution: Option<Solution> = None;
    let mut sol_trace: Vec<TracePoint> = Vec::new();
    let mut iteration: u64 = 0;
    let mut assign_ms_total: f64 = 0.0;
    let mut lacam_ms_total: f64 = 0.0;
    let mut eval_count: u64 = 0;
    let mut failed_evals: u64 = 0;

    // Alg. 1, lines 6-7 (SolveMAPF + GetCost): plan the assignment with
    // LaCAM and get the per-agent travel costs
    let evaluate = |goals: Config| -> Option<Evaluated> {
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
            let observed = match objective {
                Objective::Sol => per_sol,
                Objective::Soc => per_soc,
            };
            Evaluated {
                goals,
                observed,
                soc,
                sol,
                solution,
            }
        })
    };

    if let Some(goals) = init_goals {
        let t_lacam = Instant::now();
        let evaluated = evaluate(goals);
        let init_lacam_ms = t_lacam.elapsed().as_secs_f64() * 1000.0;
        if let Some(Evaluated {
            goals,
            observed,
            soc,
            sol,
            solution,
        }) = evaluated
        {
            assign_ms_total += init_assign_ms;
            lacam_ms_total += init_lacam_ms;
            eval_count += 1;
            best_soc = soc;
            best_sol = sol;
            init_sol = sol;
            best_goals = Some(goals.clone());
            if let Some(mt) = &mut mtrace {
                mt.solutions.push((0, solution.clone()));
            }
            best_solution = Some(solution);
            let init_obs = [Observation { goals, observed }];
            if let Some(mt) = &mut mtrace {
                mt.sigmas.push((0, 0.0));
                mt.assigns
                    .push((0, 0, sol, soc, true, init_obs[0].goals.clone()));
            }
            if feedback_enabled {
                let applied = update_matrix(&mut cost, &init_obs, alpha);
                if let Some(mt) = &mut mtrace {
                    mt.updates.extend(
                        applied
                            .into_iter()
                            .map(|(a, t, m, b, af)| (0, a, t, m, b, af)),
                    );
                }
            }
            best_cost_matrix = Some(cost.clone());
            sol_trace.push((
                0u8,
                iteration,
                eval_count,
                t_start.elapsed().as_secs_f64() * 1000.0,
                best_sol,
                best_soc,
            ));
        }
    }

    // Alg. 1, line 2 (while not interrupted)
    while t_start.elapsed().as_secs_f64() < time_limit_sec
        && (max_iterations == 0 || iteration < max_iterations)
    {
        iteration += 1;
        let elapsed = t_start.elapsed().as_secs_f64();
        let frac = elapsed / time_limit_sec;
        let cur_sigma = sigma_annealing(sigma, sigma_end, frac);
        // Alg. 1, line 3 (for k = 1..P in parallel)
        type EvalOut = Option<Evaluated>;
        let run = |k: usize, lsa: &mut SspSolver| -> (EvalOut, f64, f64) {
            let pseed = seed.wrapping_add(1 + (iteration - 1) * num_parallel + k as u64);
            let t_assign = Instant::now();
            if !lsa.sync_costs(&cost) {
                *lsa = SspSolver::build(&cost);
            }
            // Alg. 1, lines 4-5: C' = C + sigma * E, then a target
            // assignment by linear sum assignment on C'
            lsa.perturb_into(cur_sigma, pseed);
            let goals = lsa.solve().map(|(g, _)| g);
            let assign_ms = t_assign.elapsed().as_secs_f64() * 1000.0;
            let goals = match goals {
                Some(g) => g,
                None => return (None, assign_ms, 0.0),
            };
            let t_lacam = Instant::now();
            let evaluated = evaluate(goals);
            let lacam_ms = t_lacam.elapsed().as_secs_f64() * 1000.0;
            (evaluated, assign_ms, lacam_ms)
        };
        let raw: Vec<(EvalOut, f64, f64)> = if single_threaded() || lsa_solvers.len() == 1 {
            lsa_solvers
                .iter_mut()
                .enumerate()
                .map(|(k, lsa)| run(k, lsa))
                .collect()
        } else {
            let run = &run;
            std::thread::scope(|s| {
                let handles: Vec<_> = lsa_solvers
                    .iter_mut()
                    .enumerate()
                    .map(|(k, lsa)| s.spawn(move || run(k, lsa)))
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().expect("evaluation thread panicked"))
                    .collect()
            })
        };
        if let Some(mt) = &mut mtrace {
            mt.sigmas.push((iteration, cur_sigma));
        }

        let mut best_improved_this_round = false;
        let mut observations: Vec<Observation> = Vec::new();
        for (k, (res, assign_ms, lacam_ms)) in raw.into_iter().enumerate() {
            match res {
                Some(Evaluated {
                    goals,
                    observed,
                    soc,
                    sol,
                    solution,
                }) => {
                    assign_ms_total += assign_ms;
                    lacam_ms_total += lacam_ms;
                    eval_count += 1;
                    // Alg. 1, lines 8-10: track the best solution so far
                    let improved = match objective {
                        Objective::Sol => sol < best_sol,
                        Objective::Soc => soc < best_soc,
                    };
                    if improved {
                        best_improved_this_round = true;
                        best_goals = Some(goals.clone());
                        if let Some(mt) = &mut mtrace {
                            mt.solutions.push((iteration, solution.clone()));
                        }
                        best_solution = Some(solution);
                        sol_trace.push((
                            0u8,
                            iteration,
                            eval_count,
                            t_start.elapsed().as_secs_f64() * 1000.0,
                            sol,
                            soc,
                        ));
                    }
                    if sol < best_sol {
                        best_sol = sol;
                    }
                    if soc < best_soc {
                        best_soc = soc;
                    }
                    if let Some(mt) = &mut mtrace {
                        mt.assigns
                            .push((iteration, k, sol, soc, improved, goals.clone()));
                    }
                    observations.push(Observation { goals, observed });
                }
                None => {
                    failed_evals += 1;
                }
            }
        }

        if feedback_enabled {
            let applied = update_matrix(&mut cost, &observations, alpha);
            if let Some(mt) = &mut mtrace {
                mt.updates.extend(
                    applied
                        .into_iter()
                        .map(|(a, t, m, b, af)| (iteration, a, t, m, b, af)),
                );
            }
        }
        if best_improved_this_round {
            best_cost_matrix = Some(cost.clone());
        }
    }

    let comp_time_ms = t_start.elapsed().as_secs_f64() * 1000.0;
    let assign_ms_mean = if eval_count > 0 {
        assign_ms_total / eval_count as f64
    } else {
        0.0
    };
    let lacam_ms_mean = if eval_count > 0 {
        lacam_ms_total / eval_count as f64
    } else {
        0.0
    };

    IterativeResult {
        best_soc,
        best_sol,
        best_goals,
        best_solution,
        evals: eval_count,
        iterations: iteration,
        comp_time_ms,
        lb,
        init_sol,
        before_opt: best_sol,
        final_sol: None,
        assign_ms_mean,
        lacam_ms_mean,
        sol_trace,
        init_cost_matrix,
        final_cost_matrix: cost,
        best_cost_matrix,
        failed_evals,
        matrix_trace: mtrace,
    }
}

/// TACT with the optional final path optimization of Alg. 1, line 12:
/// assignment revision for revise_sec, then LaCAM3 on the best assignment.
pub fn solve_tact_then_lacam3(
    inst: &TAPFInstance,
    time_limit_sec: f64,
    revise_sec: f64,
    seed: u64,
    params: &TactParams,
) -> IterativeResult {
    let t_start = Instant::now();

    let r = solve_tact(
        inst,
        revise_sec.min(time_limit_sec).max(0.0),
        seed,
        params,
        &TactOptions::default(),
    );

    final_path_optimization(inst, r, time_limit_sec, t_start, seed)
}

pub fn solve_final_cost_matrix(
    inst: &TAPFInstance,
    time_limit_sec: f64,
    seed: u64,
    params: &TactParams,
) -> IterativeResult {
    let mut r = solve_tact(inst, time_limit_sec, seed, params, &TactOptions::default());

    let t_post = Instant::now();
    r.before_opt = r.best_sol;
    if let Some((goals, _)) = crate::ssp::linear_sum_assignment(&r.final_cost_matrix) {
        let result = solve_lacam(inst, &goals, time_limit_sec as f32, seed, true);
        if let Some(solution) = result {
            let sol: usize = per_agent_sol(&solution, &goals).iter().sum();
            let soc: usize = per_agent_soc(&solution, &goals).iter().sum();
            r.final_sol = Some(sol);
            r.best_sol = sol;
            r.best_soc = soc;
            r.best_goals = Some(goals);
            r.best_solution = Some(solution);
        }
    }
    r.comp_time_ms += t_post.elapsed().as_secs_f64() * 1000.0;
    r
}

pub struct MatrixArmResult {
    pub lap_cost: f64,

    pub sol: Option<usize>,
    pub soc: Option<usize>,
    pub lacam_ms: f64,
}

pub struct MatrixCompareResult {
    pub init_arm: MatrixArmResult,
    pub final_arm: MatrixArmResult,

    pub best_arm: MatrixArmResult,

    pub same_assignment: bool,
    pub revision_best_sol: usize,
    pub revision_best_soc: usize,
    pub iterations: u64,
    pub evals: u64,
    pub lb: f64,
    pub revision_ms: f64,
}

pub fn matrix_lacam3_compare(
    inst: &TAPFInstance,
    revise_sec: f64,
    lacam_sec: f64,
    lacam_star: bool,
    seed: u64,
    params: &TactParams,
) -> MatrixCompareResult {
    let r = solve_tact(inst, revise_sec, seed, params, &TactOptions::default());

    let run_arm = |cost: &CostMatrix| -> (Option<Config>, MatrixArmResult) {
        match crate::ssp::linear_sum_assignment(cost) {
            Some((goals, lap_cost)) => {
                let out = lacam3_anytime(inst, &goals, lacam_sec, seed, lacam_star);
                let arm = MatrixArmResult {
                    lap_cost,
                    sol: out.as_ref().map(|o| o.best_sol),
                    soc: out.as_ref().map(|o| o.best_soc),
                    lacam_ms: out.as_ref().map(|o| o.lacam_ms).unwrap_or(0.0),
                };
                (Some(goals), arm)
            }
            None => (
                None,
                MatrixArmResult {
                    lap_cost: f64::NAN,
                    sol: None,
                    soc: None,
                    lacam_ms: 0.0,
                },
            ),
        }
    };

    let (init_goals, init_arm) = run_arm(&r.init_cost_matrix);
    let (final_goals, final_arm) = run_arm(&r.final_cost_matrix);
    let best_arm = match &r.best_cost_matrix {
        Some(c) => run_arm(c).1,
        None => MatrixArmResult {
            lap_cost: f64::NAN,
            sol: None,
            soc: None,
            lacam_ms: 0.0,
        },
    };

    MatrixCompareResult {
        same_assignment: matches!((&init_goals, &final_goals), (Some(a), Some(b)) if a == b),
        init_arm,
        final_arm,
        best_arm,
        revision_best_sol: r.best_sol,
        revision_best_soc: r.best_soc,
        iterations: r.iterations,
        evals: r.evals,
        lb: r.lb,
        revision_ms: r.comp_time_ms,
    }
}
