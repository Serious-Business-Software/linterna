//! RB contract tests 1, 3 (hash part), 5, 6, 7 and 12: `agent::branch::run` in hash mode.

use agent::branch::{BranchReport, BranchSpec, Divergence, run};
use agent::{ErrorCode, GameEntry, NoProgress, Progress, StepInputs, entry};
use game::replay::GameReplay;
use game::session::Session;
use game::{Inputs, PlayerInput};
use pong::Pong;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};

fn pong() -> GameEntry {
    entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")
}

fn up() -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput {
        axis: [0, 1],
        buttons: 0,
    };
    i
}

/// A Pong run of `ticks` idle ticks from `config`.
fn recorded(config: Value, ticks: u32) -> GameReplay {
    let mut s = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for _ in 0..ticks {
        s.step(&Inputs::default());
    }
    s.record()
}

fn idle(ticks: u32) -> GameReplay {
    recorded(json!({}), ticks)
}

fn branch(replay: &GameReplay, spec: &BranchSpec) -> BranchReport {
    run(&pong(), replay, spec, &NoProgress).unwrap().0
}

fn div(tick: u32, what: &str) -> Option<Divergence> {
    Some(Divergence {
        tick,
        what: what.to_string(),
    })
}

#[test]
fn an_unchanged_branch_agrees_everywhere() {
    let replay = idle(600);
    let spec = BranchSpec {
        diff_at: vec![300, 0, 300],
        ..BranchSpec::default()
    };
    let r = branch(&replay, &spec);
    assert_eq!((r.game.as_str(), r.at, r.until), ("pong", 0, 600));
    assert_eq!(
        (r.base_diverged.clone(), r.first_divergence.clone()),
        (None, None)
    );
    assert_eq!(r.base_hash, r.branch_hash);
    assert_eq!(r.base_hash, replay.hashes[599]);
    let ticks: Vec<_> = r.diffs.iter().map(|d| (d.tick, d.diff.count)).collect();
    assert_eq!(ticks, [(0, 0), (300, 0)]);
    assert!(r.ui_rejected.is_empty());
}

#[test]
fn held_inputs_at_a_tick_diverge_on_the_next_state() {
    let replay = idle(600);
    let spec = BranchSpec {
        at: 300,
        inputs: Some(StepInputs::Hold(up())),
        ticks: Some(10),
        ..BranchSpec::default()
    };
    let r = branch(&replay, &spec);
    assert_eq!(r.first_divergence, div(301, "hash"));
    assert_eq!(r.diffs.len(), 1);
    assert_eq!(r.diffs[0].tick, 301);
    let pointers: Vec<_> = r.diffs[0]
        .diff
        .changes
        .iter()
        .map(|c| c.pointer.as_str())
        .collect();
    assert!(pointers.contains(&"/paddle_y/0"), "{pointers:?}");
    assert_ne!(r.base_hash, r.branch_hash);
}

#[test]
fn the_kept_branch_is_a_fresh_run_with_the_changed_config_and_inputs() {
    let replay = idle(400);
    let window = vec![up(), Inputs::default(), up()];
    let spec = BranchSpec {
        sets: vec!["/ball_speed=\"14\"".into()],
        at: 100,
        inputs: Some(StepInputs::PerTick(window.clone())),
        ..BranchSpec::default()
    };
    let (r, kept) = run(&pong(), &replay, &spec, &NoProgress).unwrap();
    assert_eq!(r.first_divergence, div(0, "hash"));
    let mut config: Value = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    config["ball_speed"] = json!("14");
    let mut fresh = Session::<Pong>::from_json(config, 1, 60).unwrap();
    for t in 0..400 {
        let input = if (100..103).contains(&t) {
            window[t - 100]
        } else {
            replay.inputs[t]
        };
        fresh.step(&input);
    }
    assert_eq!(kept.tick(), 400);
    assert_eq!(kept.record(), fresh.record());
    assert_eq!(r.branch_hash, fresh.hash().to_hex());
}

#[test]
fn a_no_op_config_change_answers_as_the_shared_prefix_does() {
    let replay = idle(500);
    let window = StepInputs::Hold(up());
    let plain = BranchSpec {
        at: 200,
        inputs: Some(window.clone()),
        ticks: Some(5),
        diff_at: vec![100, 450],
        ..BranchSpec::default()
    };
    let no_op = BranchSpec {
        sets: vec!["/win_score=7".into()],
        ..plain.clone()
    };
    assert_eq!(branch(&replay, &plain), branch(&replay, &no_op));
}

#[test]
fn the_base_reports_where_it_stops_reproducing_and_goes_on() {
    let replay = idle(300);
    let mut altered = replay.clone();
    altered.hashes[100] = "0123456789abcdef".into();
    let spec = BranchSpec {
        at: 150,
        inputs: Some(StepInputs::Hold(up())),
        ticks: Some(3),
        ..BranchSpec::default()
    };
    let mut r = branch(&altered, &spec);
    assert_eq!(r.base_diverged, div(101, "hash"));
    r.base_diverged = None;
    assert_eq!(r, branch(&replay, &spec));
}

#[test]
fn a_partial_config_takes_overrides_of_default_fields() {
    let replay = recorded(json!({"win_score": 3}), 120);
    let spec = BranchSpec {
        sets: vec!["/ball_speed=\"14\"".into()],
        ..BranchSpec::default()
    };
    let (_, kept) = run(&pong(), &replay, &spec, &NoProgress).unwrap();
    let config = kept.record().config;
    assert_eq!(config["win_score"], json!(3));
    assert_eq!(config["ball_speed"], json!("14"));
    assert_eq!(config["paddle_speed"], json!("16"));
}

#[test]
fn bad_requests_are_refused_before_any_step() {
    let replay = idle(100);
    let held = Some(StepInputs::Hold(up()));
    let cases = [
        (
            BranchSpec {
                sets: vec!["/ball_speed=\"14\"".into()],
                at: 5,
                ..BranchSpec::default()
            },
            ErrorCode::BadInputs,
        ),
        (
            BranchSpec {
                inputs: held.clone(),
                ..BranchSpec::default()
            },
            ErrorCode::BadInputs,
        ),
        (
            BranchSpec {
                inputs: Some(StepInputs::PerTick(vec![up()])),
                ticks: Some(2),
                ..BranchSpec::default()
            },
            ErrorCode::BadInputs,
        ),
        (
            BranchSpec {
                inputs: Some(StepInputs::PerTick(Vec::new())),
                ..BranchSpec::default()
            },
            ErrorCode::BadInputs,
        ),
        (
            BranchSpec {
                at: 95,
                inputs: held.clone(),
                ticks: Some(10),
                ..BranchSpec::default()
            },
            ErrorCode::BadInputs,
        ),
        (
            BranchSpec {
                until: Some(101),
                ..BranchSpec::default()
            },
            ErrorCode::BadInputs,
        ),
        (
            BranchSpec {
                at: 60,
                until: Some(50),
                ..BranchSpec::default()
            },
            ErrorCode::BadInputs,
        ),
        (
            BranchSpec {
                until: Some(1_000_001),
                ..BranchSpec::default()
            },
            ErrorCode::Limit,
        ),
        (
            BranchSpec {
                diff_at: vec![101],
                ..BranchSpec::default()
            },
            ErrorCode::BadInputs,
        ),
        (
            BranchSpec {
                diff_at: (0..17).collect(),
                ..BranchSpec::default()
            },
            ErrorCode::Limit,
        ),
        (
            BranchSpec {
                sets: vec!["/no_such=1".into()],
                ..BranchSpec::default()
            },
            ErrorCode::BadConfig,
        ),
        (
            BranchSpec {
                sets: vec!["/win_score=\"x\"".into()],
                ..BranchSpec::default()
            },
            ErrorCode::BadConfig,
        ),
    ];
    for (spec, code) in cases {
        let refused = run(&pong(), &replay, &spec, &NoProgress).err();
        assert_eq!(refused.map(|e| e.code), Some(code), "{spec:?}");
    }
    let mut short = replay.clone();
    short.hashes.pop();
    let refused = run(&pong(), &short, &BranchSpec::default(), &NoProgress).err();
    assert_eq!(refused.map(|e| e.code), Some(ErrorCode::Replay));
}

struct Watch {
    reports: RefCell<Vec<(u32, u32)>>,
    checks: Cell<u32>,
    stop_after: u32,
}

impl Progress for Watch {
    fn report(&self, done: u32, total: u32) {
        self.reports.borrow_mut().push((done, total));
    }
    fn cancelled(&self) -> bool {
        self.checks.set(self.checks.get() + 1);
        self.checks.get() > self.stop_after
    }
}

#[test]
fn progress_counts_lockstep_steps_and_a_cancel_stops() {
    let replay = idle(2500);
    let spec = BranchSpec {
        at: 1200,
        inputs: Some(StepInputs::Hold(up())),
        ticks: Some(2),
        ..BranchSpec::default()
    };
    let watch = Watch {
        reports: RefCell::new(Vec::new()),
        checks: Cell::new(0),
        stop_after: u32::MAX,
    };
    run(&pong(), &replay, &spec, &watch).unwrap();
    assert_eq!(
        *watch.reports.borrow(),
        [(1000, 2500), (2000, 2500), (2500, 2500)]
    );
    let stop = Watch {
        reports: RefCell::new(Vec::new()),
        checks: Cell::new(0),
        stop_after: 500,
    };
    let e = run(&pong(), &replay, &spec, &stop).err().unwrap();
    assert_eq!(e.code, ErrorCode::Cancelled);
    assert!(e.message.contains("tick 500"), "{}", e.message);
}
