use std::env;
use std::io;
use std::process::ExitCode;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use fewfc::application::computer_player::HandCountCurve;
use fewfc::domain::{RuleModuleId, RuleVersion};
use fewfc::rules::OfficialRules;
use rand::{Rng, SeedableRng, rngs::StdRng};

mod duel;
mod monitor;
mod trusted_command;

use monitor::Update;

#[derive(Clone, Copy)]
struct Experiment {
    curve: HandCountCurve,
    seats: usize,
    lookahead: bool,
}

impl Experiment {
    fn label(self) -> String {
        if self.lookahead {
            format!("lookahead={}v{}", self.seats / 2, self.seats / 2)
        } else {
            format!("curve={:?}", self.curve)
        }
    }
}

type Check<T> = Result<T, String>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("實驗中止 {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Check<()> {
    let master_seed = number("FEWFC_DUEL_SEED", 7_095_183_046_177)?;
    let pairs = number("FEWFC_DUEL_PAIRS", 1)?;
    let stall_seconds = number("FEWFC_DUEL_STALL_SECONDS", 60)?;
    if pairs == 0 || stall_seconds == 0 {
        return Err("FEWFC_DUEL_PAIRS 和 FEWFC_DUEL_STALL_SECONDS 須大於零".into());
    }
    let modules = OfficialRules::new()
        .rule_module_catalog()
        .into_iter()
        .map(|module| module.id)
        .filter(|module| RuleVersion::V5_17.allows_module(module))
        .collect::<Vec<_>>();
    let experiments = match env::var("FEWFC_DUEL_EXPERIMENT").as_deref() {
        Ok("hand-curve") => [
            HandCountCurve::DiminishingReturns,
            HandCountCurve::IncreasingReturns,
        ]
        .into_iter()
        .map(|curve| Experiment {
            curve,
            seats: 2,
            lookahead: false,
        })
        .collect::<Vec<_>>(),
        Ok("1v1") => vec![Experiment {
            curve: HandCountCurve::Linear,
            seats: 2,
            lookahead: true,
        }],
        Ok("2v2") => vec![Experiment {
            curve: HandCountCurve::Linear,
            seats: 4,
            lookahead: true,
        }],
        Ok("lookahead") | Err(env::VarError::NotPresent) => [2, 4]
            .into_iter()
            .map(|seats| Experiment {
                curve: HandCountCurve::Linear,
                seats,
                lookahead: true,
            })
            .collect(),
        _ => return Err("FEWFC_DUEL_EXPERIMENT 須為 lookahead、1v1、2v2 或 hand-curve".into()),
    };
    let lanes = experiments.len();
    let (sender, receiver) = mpsc::channel();
    for (lane, experiment) in experiments.into_iter().enumerate() {
        let sender = sender.clone();
        let modules = modules.clone();
        std::thread::spawn(move || {
            if let Err(error) =
                run_experiment(&sender, lane, experiment, &modules, master_seed, pairs)
            {
                let _ = sender.send(Update::Failed { lane, error });
            }
        });
    }
    drop(sender);
    monitor::observe(
        &receiver,
        &mut io::stdout().lock(),
        lanes,
        Duration::from_secs(5),
        Duration::from_secs(stall_seconds),
    )
}

fn number(name: &str, default: u64) -> Check<u64> {
    match env::var(name) {
        Ok(value) => value.parse().map_err(|_| format!("{name} 須為非負整數")),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(error) => Err(format!("{name} {error}")),
    }
}

fn run_experiment(
    sender: &Sender<Update>,
    lane: usize,
    experiment: Experiment,
    modules: &[RuleModuleId],
    master_seed: u64,
    pairs: u64,
) -> Check<()> {
    let send = |update| {
        sender
            .send(update)
            .map_err(|_| "觀察程序已結束".to_string())
    };
    let started = Instant::now();
    let mut seeds = StdRng::seed_from_u64(master_seed);
    let label = experiment.label();
    let (mut wins, mut losses, mut draws) = (0, 0, 0);
    for pair in 1..=pairs {
        let seed = seeds.random();
        for tuned_first in [true, false] {
            let game = format!("{label} pair={pair} seed={seed} tuned_first={tuned_first}");
            send(Update::Started {
                lane,
                game: game.clone(),
            })?;
            let result = duel::run(seed, tuned_first, experiment, modules, |progress| {
                send(Update::Progress { lane, progress })
            })?;
            send(Update::Finished {
                lane,
                result: format!(
                    "duel {game} score={} turns={} hp_margin={} | {}",
                    result.score, result.turns, result.hp_margin, result.activity,
                ),
            })?;
            match result.score {
                1 => wins += 1,
                -1 => losses += 1,
                _ => draws += 1,
            }
        }
    }
    send(Update::Summary(format!(
        "summary version=5.17 modules={} {label} master_seed={master_seed} pairs={pairs} wins={wins} losses={losses} draws={draws} elapsed={:?}",
        modules.len(),
        started.elapsed(),
    )))
}
