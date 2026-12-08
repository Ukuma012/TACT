use tact::tact as tact_solver;
use tact::json::{Json, ToJson};
use tact::{dbs_hungarian, error, graph, instance, solver, ssp_lacam3, ta_matrix};

use std::collections::HashMap;
use std::fmt::Display;
use std::str::FromStr;

const USAGE: &str = "\
Usage: tact <COMMAND> [OPTIONS]

Options take a value as `--name value` or `--name=value`; [..] is the default.

Commands:
  gen-ta                  generate a target-assignment matrix
      --map <FILE>  --num-agents <N>  --k <N>  --out <FILE>   (required)
      --seed <N> [0]
      --hotspot                      hotspot scenario
      --num-clusters <N> [1]         --cluster-radius <N> [45]
      --targets-per-cluster <N> [10] --avoid-distance <N> [0]
      --hotspot-center <corner|random> [random]
      --eq-dist                      equal-distance scenario
      --eq-dist-d <N>                fixed ring distance (default: random)

  solve                   solve a TAPF instance
      --map <FILE>  --ta <FILE>                               (required)
      --solver <tact|dbs-hungarian|ssp-lacam3|tact-lacam3|
                dbs-hungarian-lacam3|final-cost-matrix> [tact]
      --seed <N> [0]             --time-limit-sec <SEC> [10]
      --alpha <F> [0.2]          --sigma <F> [5]
      --sigma-end <F> [-1]       --num-parallel <N> [8]
      --revise-sec <SEC> [6]     --objective <sol|soc> [sol]
      --dbs-pickup-agents <N> [3]  --dbs-candidates <N> [10]  --dbs-top <N> [10]
      --eval-budget-sec <SEC> [0]  --max-iterations <N> [0]
      --sequential               keep the solver on a single thread
      --dist-init <auto|parallel|lazy> [auto]
      --result-out <FILE>        --label <KEY=VALUE> (repeatable)
      --solution-out <FILE>

  matrix-lacam3-compare   compare initial vs calibrated cost matrix
      --map <FILE>  --ta <FILE>                               (required)
      --seed <N> [0]             --revise-sec <SEC> [10]
      --lacam-sec <SEC> [5]      --lacam-initial
      --alpha <F> [0.2]          --sigma <F> [10]
      --sigma-end <F> [1]        --num-parallel <N> [8]
      --objective <sol|soc> [sol]
      --result-out <FILE>        --label <KEY=VALUE> (repeatable)

  trace-matrix            dump the cost-matrix trace of a TACT run
      --map <FILE>  --ta <FILE>  --out <DIR>                  (required)
      --seed <N> [0]             --time-limit-sec <SEC> [6]
      --alpha <F> [0.2]          --sigma <F> [5]
      --sigma-end <F> [-1]       --num-parallel <N> [8]
";

/// Parsed `--name value` / `--name=value` options and `--flag` switches.
struct Args {
    values: HashMap<String, Vec<String>>,
}

impl Args {
    fn parse(argv: &[String], flags: &[&str], options: &[&str]) -> Result<Self, String> {
        let mut values: HashMap<String, Vec<String>> = HashMap::new();
        let mut it = argv.iter();
        while let Some(arg) = it.next() {
            let Some(body) = arg.strip_prefix("--") else {
                return Err(format!("unexpected argument '{arg}'"));
            };
            let (name, inline) = match body.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (body, None),
            };
            if flags.contains(&name) {
                if inline.is_some() {
                    return Err(format!("--{name} takes no value"));
                }
                values.entry(name.to_string()).or_default();
            } else if options.contains(&name) {
                let value = match inline {
                    Some(value) => value,
                    None => it
                        .next()
                        .cloned()
                        .ok_or_else(|| format!("--{name} requires a value"))?,
                };
                values.entry(name.to_string()).or_default().push(value);
            } else {
                return Err(format!("unknown option '--{name}'"));
            }
        }
        Ok(Self { values })
    }

    fn flag(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    fn all(&self, name: &str) -> Vec<String> {
        self.values.get(name).cloned().unwrap_or_default()
    }

    fn opt<T: FromStr>(&self, name: &str) -> Result<Option<T>, String>
    where
        T::Err: Display,
    {
        match self.values.get(name).and_then(|v| v.last()) {
            None => Ok(None),
            Some(s) => s
                .parse()
                .map(Some)
                .map_err(|e| format!("invalid value '{s}' for --{name}: {e}")),
        }
    }

    fn get<T: FromStr>(&self, name: &str, default: T) -> Result<T, String>
    where
        T::Err: Display,
    {
        Ok(self.opt(name)?.unwrap_or(default))
    }

    fn req<T: FromStr>(&self, name: &str) -> Result<T, String>
    where
        T::Err: Display,
    {
        self.opt(name)?
            .ok_or_else(|| format!("missing required option --{name}"))
    }
}

#[derive(Clone)]
enum Command {
    GenTa {
        map: String,
        num_agents: usize,
        k: usize,
        seed: u64,
        out: String,
        hotspot: bool,
        num_clusters: usize,
        cluster_radius: u32,
        targets_per_cluster: usize,
        avoid_distance: usize,
        hotspot_center: HotspotCenter,
        eq_dist: bool,
        eq_dist_d: Option<usize>,
    },
    Solve {
        map: String,
        ta: String,
        seed: u64,
        time_limit_sec: f64,
        alpha: f64,
        sigma: f64,
        sigma_end: f64,
        num_parallel: u64,
        solver: SolverChoice,
        revise_sec: f64,
        dbs_pickup_agents: usize,
        dbs_candidates: usize,
        dbs_top: usize,
        objective: Objective,
        eval_budget_sec: f64,
        max_iterations: u64,
        sequential: bool,
        dist_init: DistInit,
        result_out: Option<String>,
        label: Vec<String>,
        solution_out: Option<String>,
    },
    MatrixLacam3Compare {
        map: String,
        ta: String,
        seed: u64,
        revise_sec: f64,
        lacam_sec: f64,
        lacam_initial: bool,
        alpha: f64,
        sigma: f64,
        sigma_end: f64,
        num_parallel: u64,
        objective: Objective,
        result_out: Option<String>,
        label: Vec<String>,
    },
    TraceMatrix {
        map: String,
        ta: String,
        seed: u64,
        time_limit_sec: f64,
        alpha: f64,
        sigma: f64,
        sigma_end: f64,
        num_parallel: u64,
        out: String,
    },
}

impl Command {
    fn parse(name: &str, argv: &[String]) -> Result<Self, String> {
        match name {
            "gen-ta" => {
                let a = Args::parse(
                    argv,
                    &["hotspot", "eq-dist"],
                    &[
                        "map",
                        "num-agents",
                        "k",
                        "seed",
                        "out",
                        "num-clusters",
                        "cluster-radius",
                        "targets-per-cluster",
                        "avoid-distance",
                        "hotspot-center",
                        "eq-dist-d",
                    ],
                )?;
                Ok(Command::GenTa {
                    map: a.req("map")?,
                    num_agents: a.req("num-agents")?,
                    k: a.req("k")?,
                    seed: a.get("seed", 0)?,
                    out: a.req("out")?,
                    hotspot: a.flag("hotspot"),
                    num_clusters: a.get("num-clusters", 1)?,
                    cluster_radius: a.get("cluster-radius", 45)?,
                    targets_per_cluster: a.get("targets-per-cluster", 10)?,
                    avoid_distance: a.get("avoid-distance", 0)?,
                    hotspot_center: a.get("hotspot-center", HotspotCenter::Random)?,
                    eq_dist: a.flag("eq-dist"),
                    eq_dist_d: a.opt("eq-dist-d")?,
                })
            }
            "solve" => {
                let a = Args::parse(
                    argv,
                    &["sequential"],
                    &[
                        "map",
                        "ta",
                        "seed",
                        "time-limit-sec",
                        "alpha",
                        "sigma",
                        "sigma-end",
                        "num-parallel",
                        "solver",
                        "revise-sec",
                        "dbs-pickup-agents",
                        "dbs-candidates",
                        "dbs-top",
                        "objective",
                        "eval-budget-sec",
                        "max-iterations",
                        "dist-init",
                        "result-out",
                        "label",
                        "solution-out",
                    ],
                )?;
                Ok(Command::Solve {
                    map: a.req("map")?,
                    ta: a.req("ta")?,
                    seed: a.get("seed", 0)?,
                    time_limit_sec: a.get("time-limit-sec", 10.0)?,
                    alpha: a.get("alpha", 0.2)?,
                    sigma: a.get("sigma", 5.0)?,
                    sigma_end: a.get("sigma-end", -1.0)?,
                    num_parallel: a.get("num-parallel", 8)?,
                    solver: a.get("solver", SolverChoice::TACT)?,
                    revise_sec: a.get("revise-sec", 6.0)?,
                    dbs_pickup_agents: a.get("dbs-pickup-agents", 3)?,
                    dbs_candidates: a.get("dbs-candidates", 10)?,
                    dbs_top: a.get("dbs-top", 10)?,
                    objective: a.get("objective", Objective::Sol)?,
                    eval_budget_sec: a.get("eval-budget-sec", 0.0)?,
                    max_iterations: a.get("max-iterations", 0)?,
                    sequential: a.flag("sequential"),
                    dist_init: a.get("dist-init", DistInit::Auto)?,
                    result_out: a.opt("result-out")?,
                    label: a.all("label"),
                    solution_out: a.opt("solution-out")?,
                })
            }
            "matrix-lacam3-compare" => {
                let a = Args::parse(
                    argv,
                    &["lacam-initial"],
                    &[
                        "map",
                        "ta",
                        "seed",
                        "revise-sec",
                        "lacam-sec",
                        "alpha",
                        "sigma",
                        "sigma-end",
                        "num-parallel",
                        "objective",
                        "result-out",
                        "label",
                    ],
                )?;
                Ok(Command::MatrixLacam3Compare {
                    map: a.req("map")?,
                    ta: a.req("ta")?,
                    seed: a.get("seed", 0)?,
                    revise_sec: a.get("revise-sec", 10.0)?,
                    lacam_sec: a.get("lacam-sec", 5.0)?,
                    lacam_initial: a.flag("lacam-initial"),
                    alpha: a.get("alpha", 0.2)?,
                    sigma: a.get("sigma", 10.0)?,
                    sigma_end: a.get("sigma-end", 1.0)?,
                    num_parallel: a.get("num-parallel", 8)?,
                    objective: a.get("objective", Objective::Sol)?,
                    result_out: a.opt("result-out")?,
                    label: a.all("label"),
                })
            }
            "trace-matrix" => {
                let a = Args::parse(
                    argv,
                    &[],
                    &[
                        "map",
                        "ta",
                        "seed",
                        "time-limit-sec",
                        "alpha",
                        "sigma",
                        "sigma-end",
                        "num-parallel",
                        "out",
                    ],
                )?;
                Ok(Command::TraceMatrix {
                    map: a.req("map")?,
                    ta: a.req("ta")?,
                    seed: a.get("seed", 0)?,
                    time_limit_sec: a.get("time-limit-sec", 6.0)?,
                    alpha: a.get("alpha", 0.2)?,
                    sigma: a.get("sigma", 5.0)?,
                    sigma_end: a.get("sigma-end", -1.0)?,
                    num_parallel: a.get("num-parallel", 8)?,
                    out: a.req("out")?,
                })
            }
            other => Err(format!("unknown command '{other}'")),
        }
    }

    /// Parses the process arguments; prints usage and exits on `--help` or
    /// on a malformed command line.
    fn from_env() -> Self {
        let argv: Vec<String> = std::env::args().skip(1).collect();
        if argv.iter().any(|a| a == "--help" || a == "-h") {
            print!("{USAGE}");
            std::process::exit(0);
        }
        let parsed = match argv.split_first() {
            Some((name, rest)) => Self::parse(name, rest),
            None => Err("missing command".to_string()),
        };
        parsed.unwrap_or_else(|e| {
            eprintln!("error: {e}\n\nFor usage, run: tact --help");
            std::process::exit(2);
        })
    }
}

/// `FromStr` over a fixed set of command-line names.
macro_rules! cli_enum {
    ($ty:ident { $($name:literal => $variant:ident),+ $(,)? }) => {
        impl FromStr for $ty {
            type Err = String;
            fn from_str(s: &str) -> Result<Self, String> {
                match s {
                    $($name => Ok($ty::$variant),)+
                    _ => Err(format!("expected one of: {}", [$($name),+].join(", "))),
                }
            }
        }
    };
}

/// Declares a struct that serializes to a JSON object, one key per field in
/// declaration order.
macro_rules! json_record {
    (struct $name:ident { $($field:ident : $ty:ty),* $(,)? }) => {
        struct $name {
            $($field: $ty),*
        }

        impl ToJson for $name {
            fn to_json(&self) -> Json {
                Json::Object(vec![
                    $((
                        stringify!($field).trim_start_matches("r#").to_string(),
                        self.$field.to_json(),
                    )),*
                ])
            }
        }
    };
}

#[derive(Clone, Copy, Debug)]
enum DistInit {
    Auto,
    Parallel,
    Lazy,
}

cli_enum!(DistInit { "auto" => Auto, "parallel" => Parallel, "lazy" => Lazy });

impl From<DistInit> for Option<bool> {
    fn from(d: DistInit) -> Self {
        match d {
            DistInit::Auto => None,
            DistInit::Parallel => Some(true),
            DistInit::Lazy => Some(false),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum HotspotCenter {
    Corner,
    Random,
}

cli_enum!(HotspotCenter { "corner" => Corner, "random" => Random });

#[derive(Clone, Copy, Debug)]
enum SolverChoice {
    TACT,
    DbsHungarian,
    SSPLacam3,
    TACTLacam3,
    DbsHungarianLacam3,
    FinalCostMatrix,
}

cli_enum!(SolverChoice {
    "tact" => TACT,
    "dbs-hungarian" => DbsHungarian,
    "ssp-lacam3" => SSPLacam3,
    "tact-lacam3" => TACTLacam3,
    "dbs-hungarian-lacam3" => DbsHungarianLacam3,
    "final-cost-matrix" => FinalCostMatrix,
});

#[derive(Clone, Copy, Debug)]
enum Objective {
    Sol,
    Soc,
}

cli_enum!(Objective { "sol" => Sol, "soc" => Soc });

impl From<Objective> for solver::Objective {
    fn from(value: Objective) -> Self {
        match value {
            Objective::Sol => solver::Objective::Sol,
            Objective::Soc => solver::Objective::Soc,
        }
    }
}

fn solver_cli_name(s: SolverChoice) -> &'static str {
    match s {
        SolverChoice::TACT => "tact",
        SolverChoice::DbsHungarian => "dbs-hungarian",
        SolverChoice::SSPLacam3 => "ssp-lacam3",
        SolverChoice::TACTLacam3 => "tact-lacam3",
        SolverChoice::DbsHungarianLacam3 => "dbs-hungarian-lacam3",
        SolverChoice::FinalCostMatrix => "final-cost-matrix",
    }
}

json_record! {
    struct ResultRecord {
        format_version: u32,
        instance: InstanceRecord,
        labels: std::collections::BTreeMap<String, String>,
        config: ConfigRecord,
        result: SolveResultRecord,
        trace: Vec<TraceRecord>,
    }
}

json_record! {
    struct InstanceRecord {
        map: String,
        ta: String,
        num_agents: usize,
    }
}

json_record! {
    struct ConfigRecord {
        solver: &'static str,
        seed: u64,
        time_limit_sec: f64,
        revise_sec: f64,
        alpha: f64,
        sigma: f64,
        sigma_end: f64,
        num_parallel: u64,
        objective: &'static str,
        eval_budget_sec: f64,
        max_iterations: u64,
        sequential: bool,
        dist_init: &'static str,
        dbs: DbsRecord,
    }
}

json_record! {
    struct DbsRecord {
        pickup_agents: usize,
        hungarian_candidates: usize,
        top_candidates: usize,
    }
}

json_record! {
    struct SolveResultRecord {
        solved: bool,
        flowtime: Option<usize>,
        travel_loss: Option<usize>,
        lower_bound: f64,
        initial_travel_loss: Option<usize>,
        travel_loss_before_path_opt: Option<usize>,
        travel_loss_after_path_opt: Option<usize>,
        iterations: u64,
        evaluations: u64,
        failed_evaluations: u64,
        elapsed_ms: f64,
        assignment_ms_mean: f64,
        lacam_ms_mean: f64,
    }
}

json_record! {
    struct TraceRecord {
        phase: &'static str,
        iteration: u64,
        evaluations: u64,
        elapsed_ms: f64,
        travel_loss: usize,
        flowtime: usize,
    }
}

impl ResultRecord {
    #[allow(clippy::too_many_arguments)]
    fn new(
        map: &str,
        ta: &str,
        inst: &instance::Instance,
        labels: std::collections::BTreeMap<String, String>,
        solver_choice: SolverChoice,
        seed: u64,
        time_limit_sec: f64,
        revise_sec: f64,
        alpha: f64,
        sigma: f64,
        sigma_end: f64,
        num_parallel: u64,
        objective: Objective,
        eval_budget_sec: f64,
        max_iterations: u64,
        sequential: bool,
        dist_init: DistInit,
        dbs_pickup_agents: usize,
        dbs_candidates: usize,
        dbs_top: usize,
        r: &solver::IterativeResult,
    ) -> Self {
        let solved = r.best_soc != usize::MAX;
        let opt = |v: usize| if solved { Some(v) } else { None };
        Self {
            format_version: 1,
            instance: InstanceRecord {
                map: map.to_string(),
                ta: ta.to_string(),
                num_agents: inst.num_agents,
            },
            labels,
            config: ConfigRecord {
                solver: solver_cli_name(solver_choice),
                seed,
                time_limit_sec,
                revise_sec,
                alpha,
                sigma,
                sigma_end,
                num_parallel,
                objective: match objective {
                    Objective::Sol => "sol",
                    Objective::Soc => "soc",
                },
                eval_budget_sec,
                max_iterations,
                sequential,
                dist_init: match dist_init {
                    DistInit::Auto => "auto",
                    DistInit::Parallel => "parallel",
                    DistInit::Lazy => "lazy",
                },
                dbs: DbsRecord {
                    pickup_agents: dbs_pickup_agents,
                    hungarian_candidates: dbs_candidates,
                    top_candidates: dbs_top,
                },
            },
            result: SolveResultRecord {
                solved,
                flowtime: opt(r.best_soc),
                travel_loss: opt(r.best_sol),
                lower_bound: r.lb,
                initial_travel_loss: (r.init_sol != usize::MAX).then_some(r.init_sol),
                travel_loss_before_path_opt: (r.before_opt != usize::MAX).then_some(r.before_opt),
                travel_loss_after_path_opt: r.final_sol,
                iterations: r.iterations,
                evaluations: r.evals,
                failed_evaluations: r.failed_evals,
                elapsed_ms: r.comp_time_ms,
                assignment_ms_mean: r.assign_ms_mean,
                lacam_ms_mean: r.lacam_ms_mean,
            },
            trace: r
                .sol_trace
                .iter()
                .map(|&(phase, iteration, evaluations, elapsed_ms, sol, soc)| TraceRecord {
                    phase: if phase == 0 { "revision" } else { "path_opt" },
                    iteration,
                    evaluations,
                    elapsed_ms,
                    travel_loss: sol,
                    flowtime: soc,
                })
                .collect(),
        }
    }
}

json_record! {
    struct MatrixCompareRecord {
        format_version: u32,
        instance: InstanceRecord,
        labels: std::collections::BTreeMap<String, String>,
        config: MatrixCompareConfigRecord,
        revision: RevisionRecord,
        arms: ArmsRecord,
        same_assignment: bool,
    }
}

json_record! {
    struct MatrixCompareConfigRecord {
        seed: u64,
        revise_sec: f64,
        lacam_sec: f64,
        lacam_star: bool,
        alpha: f64,
        sigma: f64,
        sigma_end: f64,
        num_parallel: u64,
        objective: &'static str,
    }
}

json_record! {
    struct RevisionRecord {
        flowtime: usize,
        travel_loss: usize,
        lower_bound: f64,
        iterations: u64,
        evaluations: u64,
        elapsed_ms: f64,
    }
}

json_record! {
    struct ArmsRecord {
        init: MatrixArmRecord,
        r#final: MatrixArmRecord,
        best: MatrixArmRecord,
    }
}

json_record! {
    struct MatrixArmRecord {
        predicted_cost: f64,
        solved: bool,
        flowtime: Option<usize>,
        travel_loss: Option<usize>,
        lacam_ms: f64,
    }
}

fn main() -> error::Result<()> {
    match Command::from_env() {
        Command::GenTa {
            map,
            num_agents,
            k,
            seed,
            out,
            hotspot,
            num_clusters,
            cluster_radius,
            targets_per_cluster,
            avoid_distance,
            hotspot_center,
            eq_dist,
            eq_dist_d,
        } => {
            let g = graph::Graph::from_movingai_file(&map)?;
            let (starts, ta) = if hotspot {
                ta_matrix::generate_hotspot(
                    &g,
                    num_agents,
                    num_clusters,
                    cluster_radius,
                    targets_per_cluster,
                    avoid_distance,
                    matches!(hotspot_center, HotspotCenter::Random),
                    seed,
                )
            } else if eq_dist {
                ta_matrix::generate_eq_dist(&g, num_agents, k, eq_dist_d, seed)
            } else {
                ta_matrix::generate_random(&g, num_agents, k, seed)
            };
            ta_matrix::write_to_file(&starts, &ta, &map, seed, &out)?;
            println!("wrote {} agents x {} targets to {}", num_agents, k, out);
            println!("done!");
        }
        Command::Solve {
            map,
            ta,
            seed,
            time_limit_sec,
            alpha,
            sigma,
            sigma_end,
            num_parallel,
            solver,
            revise_sec,
            dbs_pickup_agents,
            dbs_candidates,
            dbs_top,
            objective,
            eval_budget_sec,
            max_iterations,
            sequential,
            dist_init,
            result_out,
            label,
            solution_out,
        } => {
            solver::set_single_threaded(sequential);
            let inst = instance::Instance::new(&ta, &map)?;

            let params = tact_solver::TactParams {
                alpha,
                sigma,
                sigma_end,
                num_parallel,
                objective: objective.into(),
            };
            let r = match solver {
                SolverChoice::TACT => tact_solver::solve_tact(
                    &inst,
                    time_limit_sec,
                    seed,
                    &params,
                    &tact_solver::TactOptions {
                        eval_budget_sec,
                        max_iterations,
                        dist_init: dist_init.into(),
                        ..Default::default()
                    },
                ),
                SolverChoice::DbsHungarian => dbs_hungarian::solve_dbs_hungarian(
                    &inst,
                    time_limit_sec,
                    seed,
                    &dbs_hungarian::DbsParams {
                        num_pickup_agents: dbs_pickup_agents,
                        num_hungarian_candidates: dbs_candidates,
                        num_top_candidates: dbs_top,
                    },
                    eval_budget_sec,
                    dist_init.into(),
                ),
                SolverChoice::SSPLacam3 => {
                    ssp_lacam3::solve_ssp_then_lacam3(&inst, time_limit_sec, seed)
                }
                SolverChoice::TACTLacam3 => {
                    tact_solver::solve_tact_then_lacam3(&inst, time_limit_sec, revise_sec, seed, &params)
                }
                SolverChoice::FinalCostMatrix => {
                    tact_solver::solve_final_cost_matrix(&inst, time_limit_sec, seed, &params)
                }
                SolverChoice::DbsHungarianLacam3 => dbs_hungarian::solve_dbs_hungarian_then_lacam3(
                    &inst,
                    time_limit_sec,
                    revise_sec,
                    seed,
                    &dbs_hungarian::DbsParams {
                        num_pickup_agents: dbs_pickup_agents,
                        num_hungarian_candidates: dbs_candidates,
                        num_top_candidates: dbs_top,
                    },
                ),
            };

            let map_base = std::path::Path::new(&map)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&map);
            let solver_params = match solver {
                SolverChoice::TACT | SolverChoice::TACTLacam3 | SolverChoice::FinalCostMatrix => {
                    format!(" (alpha {alpha}, sigma {sigma}, P {num_parallel})")
                }
                _ => String::new(),
            };
            println!(
                "instance : {map_base}, {} agents, seed {seed}",
                inst.num_agents
            );
            println!("solver   : {}{solver_params}", solver_cli_name(solver));
            if r.best_soc == usize::MAX {
                println!("flowtime : no solution found within the time limit");
            } else {
                println!(
                    "flowtime : {}  (lower bound {:.0}, ratio {:.3})",
                    r.best_soc,
                    r.lb,
                    r.best_soc as f64 / r.lb.max(1.0)
                );
            }
            println!(
                "runtime  : {} iterations, {:.1} s",
                r.iterations,
                r.comp_time_ms / 1000.0
            );

            if let Some(path) = result_out {
                let mut labels = std::collections::BTreeMap::new();
                for kv in &label {
                    match kv.split_once('=') {
                        Some((k, v)) => {
                            labels.insert(k.to_string(), v.to_string());
                        }
                        None => {
                            eprintln!("bad --label (expected key=value): {kv}");
                            std::process::exit(1);
                        }
                    }
                }
                let record = ResultRecord::new(
                    &map, &ta, &inst, labels, solver, seed, time_limit_sec, revise_sec, alpha,
                    sigma, sigma_end, num_parallel, objective, eval_budget_sec, max_iterations,
                    sequential, dist_init, dbs_pickup_agents, dbs_candidates, dbs_top, &r,
                );
                std::fs::write(&path, record.to_json().to_string_pretty())?;
                println!("result   : wrote {path}");
            }

            if let Some(path) = solution_out {
                write_solution_file(&path, &inst, &map, &format!("{solver:?}"), seed, &r)?;
                match &r.best_solution {
                    Some(s) => println!(
                        "wrote solution (makespan {}) to {path}",
                        s.len().saturating_sub(1)
                    ),
                    None => println!("no solution found; wrote solved=0 marker to {path}"),
                }
            }
        }
        Command::MatrixLacam3Compare {
            map,
            ta,
            seed,
            revise_sec,
            lacam_sec,
            lacam_initial,
            alpha,
            sigma,
            sigma_end,
            num_parallel,
            objective,
            result_out,
            label,
        } => {
            let inst = instance::Instance::new(&ta, &map)?;
            let r = tact_solver::matrix_lacam3_compare(
                &inst,
                revise_sec,
                lacam_sec,
                !lacam_initial,
                seed,
                &tact_solver::TactParams {
                    alpha,
                    sigma,
                    sigma_end,
                    num_parallel,
                    objective: objective.into(),
                },
            );

            let map_base = std::path::Path::new(&map)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&map);
            println!(
                "instance : {map_base}, {} agents, seed {seed}",
                inst.num_agents
            );
            println!(
                "revision : flowtime {} (lower bound {:.0}) in {} iterations, {:.1} s",
                r.revision_best_soc,
                r.lb,
                r.iterations,
                r.revision_ms / 1000.0
            );
            let show = |arm: &tact_solver::MatrixArmResult, name: &str| {
                match arm.soc {
                    Some(soc) => println!(
                        "{name:9}: predicted {:.0} -> flowtime {soc}",
                        arm.lap_cost
                    ),
                    None => println!("{name:9}: predicted {:.0} -> no solution", arm.lap_cost),
                }
            };
            show(&r.init_arm, "init");
            show(&r.final_arm, "final");
            show(&r.best_arm, "best");
            if r.same_assignment {
                println!("note     : init and final matrices produced the identical assignment");
            }

            if let Some(path) = result_out {
                let mut labels = std::collections::BTreeMap::new();
                for kv in &label {
                    match kv.split_once('=') {
                        Some((k, v)) => {
                            labels.insert(k.to_string(), v.to_string());
                        }
                        None => {
                            eprintln!("bad --label (expected key=value): {kv}");
                            std::process::exit(1);
                        }
                    }
                }
                let arm = |a: &tact_solver::MatrixArmResult| MatrixArmRecord {
                    predicted_cost: a.lap_cost,
                    solved: a.soc.is_some(),
                    flowtime: a.soc,
                    travel_loss: a.sol,
                    lacam_ms: a.lacam_ms,
                };
                let record = MatrixCompareRecord {
                    format_version: 1,
                    instance: InstanceRecord {
                        map: map.to_string(),
                        ta: ta.to_string(),
                        num_agents: inst.num_agents,
                    },
                    labels,
                    config: MatrixCompareConfigRecord {
                        seed,
                        revise_sec,
                        lacam_sec,
                        lacam_star: !lacam_initial,
                        alpha,
                        sigma,
                        sigma_end,
                        num_parallel,
                        objective: match objective {
                            Objective::Sol => "sol",
                            Objective::Soc => "soc",
                        },
                    },
                    revision: RevisionRecord {
                        flowtime: r.revision_best_soc,
                        travel_loss: r.revision_best_sol,
                        lower_bound: r.lb,
                        iterations: r.iterations,
                        evaluations: r.evals,
                        elapsed_ms: r.revision_ms,
                    },
                    arms: ArmsRecord {
                        init: arm(&r.init_arm),
                        r#final: arm(&r.final_arm),
                        best: arm(&r.best_arm),
                    },
                    same_assignment: r.same_assignment,
                };
                std::fs::write(&path, record.to_json().to_string_pretty())?;
                println!("result   : wrote {path}");
            }
        }
        Command::TraceMatrix {
            map,
            ta,
            seed,
            time_limit_sec,
            alpha,
            sigma,
            sigma_end,
            num_parallel,
            out,
        } => {
            let inst = instance::Instance::new(&ta, &map)?;
            std::fs::create_dir_all(&out)?;

            let r = tact_solver::solve_tact(
                &inst,
                time_limit_sec,
                seed,
                &tact_solver::TactParams {
                    alpha,
                    sigma,
                    sigma_end,
                    num_parallel,
                    objective: solver::Objective::Sol,
                },
                &tact_solver::TactOptions {
                    collect_matrix_trace: true,
                    ..Default::default()
                },
            );
            let mt = r.matrix_trace.as_ref().expect("matrix trace requested");

            write_cost_csv(&format!("{out}/init.csv"), &r.init_cost_matrix)?;

            let mut s = String::from("iteration,sigma\n");
            for (iteration, sig) in &mt.sigmas {
                s.push_str(&format!("{iteration},{sig}\n"));
            }
            std::fs::write(format!("{out}/sigmas.csv"), s)?;

            let mut s = String::from("iteration,agent,target,obs_mean,est_before,est_after\n");
            for (iteration, a, t, obs, before, after) in &mt.updates {
                s.push_str(&format!("{iteration},{a},{t},{obs},{before},{after}\n"));
            }
            std::fs::write(format!("{out}/updates.csv"), s)?;

            let mut s = String::from("iteration,candidate,sol,soc,improved,targets\n");
            for (iteration, slot, sol, soc, improved, goals) in &mt.assigns {
                let targets: Vec<String> = goals.iter().map(|t| t.to_string()).collect();
                s.push_str(&format!(
                    "{iteration},{slot},{sol},{soc},{},{}\n",
                    *improved as u8,
                    targets.join(" ")
                ));
            }
            std::fs::write(format!("{out}/assigns.csv"), s)?;

            let mut s = String::from("iteration,agent,path\n");
            for (iteration, solution) in &mt.solutions {
                for a in 0..inst.num_agents {
                    let path: Vec<String> = solution.iter().map(|cfg| cfg[a].to_string()).collect();
                    s.push_str(&format!("{iteration},{a},{}\n", path.join(" ")));
                }
            }
            std::fs::write(format!("{out}/paths.csv"), s)?;

            let meta = format!(
                "map: {map}\nta: {ta}\nseed: {seed}\nalpha: {alpha}\nsigma: {sigma}\nsigma_end: {sigma_end}\ntime_limit_sec: {time_limit_sec}\nnum_parallel: {num_parallel}\nnum_agents: {}\nbest_sol: {}\ninit_sol: {}\nlb: {}\nevals: {}\nrounds: {}\n",
                inst.num_agents, r.best_sol, r.init_sol, r.lb, r.evals, r.iterations,
            );
            std::fs::write(format!("{out}/meta.txt"), meta)?;

            println!(
                "trace-matrix: best_sol={} evals={} iterations={} updates={} assigns={} -> {out}",
                r.best_sol,
                r.evals,
                r.iterations,
                mt.updates.len(),
                mt.assigns.len()
            );
        }
    }

    Ok(())
}

fn write_solution_file(
    path: &str,
    inst: &instance::Instance,
    map_file: &str,
    solver_name: &str,
    seed: u64,
    r: &solver::IterativeResult,
) -> error::Result<()> {
    let fmt_config = |config: &[usize]| -> String {
        config
            .iter()
            .map(|&id| {
                let (x, y) = graph::coord(&inst.graph, id);
                format!("({x},{y})")
            })
            .collect::<Vec<_>>()
            .join(",")
    };

    let (solved, soc, sol, makespan) = match (&r.best_solution, &r.best_goals) {
        (Some(solution), Some(goals)) => (
            1,
            solver::per_agent_soc(solution, goals).iter().sum::<usize>(),
            solver::per_agent_sol(solution, goals).iter().sum::<usize>(),
            solution.len().saturating_sub(1),
        ),
        _ => (0, 0, 0, 0),
    };

    let mut s = String::new();
    s.push_str(&format!("agents={}\n", inst.num_agents));
    s.push_str(&format!("map_file={map_file}\n"));
    s.push_str(&format!("solver={solver_name}\n"));
    s.push_str(&format!("solved={solved}\n"));
    s.push_str(&format!("soc={soc}\n"));
    s.push_str(&format!("sum_of_loss={sol}\n"));
    s.push_str(&format!("makespan={makespan}\n"));
    s.push_str(&format!("comp_time={}\n", r.comp_time_ms as u64));
    s.push_str(&format!("seed={seed}\n"));
    s.push_str(&format!("starts={}\n", fmt_config(&inst.starts)));
    let goals_line = r.best_goals.as_deref().map(&fmt_config).unwrap_or_default();
    s.push_str(&format!("goals={goals_line}\n"));
    s.push_str("solution=\n");
    if let Some(solution) = &r.best_solution {
        for (t, config) in solution.iter().enumerate() {
            s.push_str(&format!("{t}:{}\n", fmt_config(config)));
        }
    }

    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, s)?;
    Ok(())
}

fn write_cost_csv(path: &str, cost: &solver::CostMatrix) -> error::Result<()> {
    let mut s = String::from("agent,target,cost\n");
    for (a, row) in cost.iter().enumerate() {
        let mut entries: Vec<(usize, f64)> = row.iter().map(|(&t, &c)| (t, c)).collect();
        entries.sort_unstable_by_key(|(t, _)| *t);
        for (t, c) in entries {
            s.push_str(&format!("{a},{t},{c}\n"));
        }
    }
    std::fs::write(path, s)?;
    Ok(())
}
