//! The catch rule from the spec: after both have moved this tick, a wanderer on the player's cell, or the two having
//! swapped cells, is a catch. Being partway through moves toward each other is not. Also the noise radius boundary.

use game::{Game, Inputs, TickCtx, buttons};
use lantern::maze::SIDES;
use lantern::rules::Mover;
use lantern::{Lantern, LanternConfig, LanternState, Phase};

fn fresh(extra: serde_json::Value) -> LanternState {
    let c: LanternConfig = serde_json::from_value(extra).unwrap();
    Lantern::init(&c, 1).unwrap()
}

fn tick(s: &mut LanternState, inputs: &Inputs, t: u32) -> Vec<(&'static str, u32, i32)> {
    let mut ctx = TickCtx::new(1, t);
    Lantern::tick(s, inputs, &mut ctx);
    ctx.events()
        .iter()
        .map(|e| (e.kind, e.id, e.value))
        .collect()
}

fn toward(s: &LanternState, from: usize, to: usize, run: bool) -> Inputs {
    let side = SIDES
        .into_iter()
        .find(|&d| s.maze.step(from, d) == Some(to))
        .unwrap();
    let mut i = Inputs::default();
    i.players[0].axis = match side {
        1 => [0, 1],
        2 => [1, 0],
        4 => [0, -1],
        _ => [-1, 0],
    };
    if run {
        i.players[0].buttons = buttons::ACTION;
    }
    i
}

#[test]
fn a_wanderer_on_its_way_is_not_a_catch_until_it_arrives() {
    let mut s = fresh(serde_json::json!({"wanderers": 1, "wander_ticks": 14}));
    let next = s.maze.exits(0).next().unwrap();
    s.wanderers[0].mover = Mover::new(next);
    s.wanderers[0].target = Some(0);
    for t in 0..13 {
        tick(&mut s, &Inputs::default(), t);
        assert_eq!(s.phase, Phase::Playing, "tick {t}: still on its way");
    }
    let events = tick(&mut s, &Inputs::default(), 13);
    assert_eq!(s.phase, Phase::Caught { by: 0 });
    assert_eq!(events, vec![("caught", 0, 14)]);
}

#[test]
fn swapping_cells_in_the_same_tick_is_a_catch() {
    let mut s = fresh(serde_json::json!({"wanderers": 1, "wander_ticks": 8, "walk_ticks": 8}));
    let next = s.maze.exits(0).next().unwrap();
    s.wanderers[0].mover = Mover::new(next);
    s.wanderers[0].target = Some(0);
    let go = toward(&s, 0, next, false);
    for t in 0..7 {
        tick(&mut s, &go, t);
        assert_eq!(
            s.phase,
            Phase::Playing,
            "tick {t}: passing, not yet swapped"
        );
    }
    tick(&mut s, &go, 7);
    assert_eq!((s.player.at, s.wanderers[0].mover.at), (next, 0));
    assert_eq!(s.phase, Phase::Caught { by: 0 });
}

#[test]
fn following_into_the_cell_a_wanderer_just_left_is_not_a_catch() {
    let mut s = fresh(serde_json::json!({"wanderers": 1, "wander_ticks": 8, "walk_ticks": 8}));
    let a = s.maze.exits(0).next().unwrap();
    let b = s.maze.exits(a).find(|&c| c != 0).unwrap();
    s.wanderers[0].mover = Mover::new(a);
    s.wanderers[0].target = Some(b);
    let go = toward(&s, 0, a, false);
    for t in 0..8 {
        tick(&mut s, &go, t);
    }
    assert_eq!((s.player.at, s.wanderers[0].mover.at), (a, b));
    assert_eq!(s.phase, Phase::Playing);
}

#[test]
fn a_noise_reaches_exactly_noise_cells_and_no_further() {
    for noise in [3, 6] {
        let mut s = fresh(serde_json::json!({"wanderers": 2, "noise": noise}));
        let d = s.maze.distances(&[0]);
        let edge = (0..s.maze.cells()).find(|&c| d[c] == noise).unwrap();
        let past = (0..s.maze.cells()).find(|&c| d[c] == noise + 1).unwrap();
        s.wanderers[0].mover = Mover::new(edge);
        s.wanderers[1].mover = Mover::new(past);
        let first = s.maze.exits(0).next().unwrap();
        let run = toward(&s, 0, first, true);
        let events = tick(&mut s, &run, 0);
        assert!(
            events.contains(&("heard", 0, 0)),
            "noise {noise}: {events:?}"
        );
        assert!(
            !events.iter().any(|e| e.0 == "heard" && e.1 == 1),
            "noise {noise}: {events:?}"
        );
        assert_eq!(
            (s.wanderers[0].target, s.wanderers[1].target),
            (Some(0), None)
        );
    }
}

#[test]
fn a_recorded_run_holding_shift_through_the_corridors_replays_to_its_golden_hash() {
    // Recorded on seed 1: Shift held while walking the shortest path to the exit, so every step makes a noise and
    // wanderers in range take targets. It escapes at tick 120.
    let r = game::replay::load_game_replay(include_str!("data/shift_run.json")).unwrap();
    assert_eq!(game::replay::verify::<Lantern>(&r).unwrap(), None);
    let kinds: Vec<&str> = r.events.iter().flatten().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds.iter().filter(|k| **k == "noise").count(), 30);
    assert_eq!(kinds.iter().filter(|k| **k == "heard").count(), 7);
    assert_eq!(kinds.last(), Some(&"escaped"));
    assert_eq!(r.hashes.len(), 120);
    assert_eq!(
        r.hashes.last().map(String::as_str),
        Some("ef6dc54e18766d98")
    );
}
