use game::replay::verify;
use game::session::Session;
use game::{Game, Inputs, TickCtx, buttons};
use lantern::maze::{EAST, NORTH, SIDES, SOUTH, WEST};
use lantern::rules::{Mover, lit};
use lantern::{Lantern, LanternConfig, LanternState, Phase};

fn config(extra: serde_json::Value) -> LanternConfig {
    serde_json::from_value(extra).unwrap()
}

fn fresh(extra: serde_json::Value) -> LanternState {
    Lantern::init(&config(extra), 1).unwrap()
}

fn tick(s: &mut LanternState, inputs: &Inputs, t: u32) -> Vec<(&'static str, u32, i32)> {
    let mut ctx = TickCtx::new(1, t);
    Lantern::tick(s, inputs, &mut ctx);
    ctx.events()
        .iter()
        .map(|e| (e.kind, e.id, e.value))
        .collect()
}

/// Input pushing toward `side`, running when `run` is set.
fn push(side: u8, run: bool) -> Inputs {
    let mut i = Inputs::default();
    i.players[0].axis = match side {
        NORTH => [0, 1],
        EAST => [1, 0],
        SOUTH => [0, -1],
        _ => [-1, 0],
    };
    if run {
        i.players[0].buttons = buttons::ACTION;
    }
    i
}

fn open_side(s: &LanternState, cell: usize) -> u8 {
    SIDES
        .into_iter()
        .find(|&d| s.maze.step(cell, d).is_some())
        .unwrap()
}

#[test]
fn walls_block_movement_and_an_open_side_takes_walk_ticks() {
    let mut s = fresh(serde_json::json!({"wanderers": 0}));
    for side in [NORTH, WEST] {
        for t in 0..40 {
            tick(&mut s, &push(side, false), t);
        }
        assert_eq!((s.player.at, s.player.next), (0, None), "side {side}");
    }
    let side = open_side(&s, 0);
    let to = s.maze.step(0, side).unwrap();
    for t in 0..8 {
        assert_eq!(s.player.at, 0, "tick {t}");
        tick(&mut s, &push(side, false), t);
    }
    assert_eq!(s.player.at, to);
}

#[test]
fn running_is_twice_as_fast_and_makes_a_noise_each_step() {
    let mut s = fresh(serde_json::json!({"wanderers": 0}));
    let side = open_side(&s, 0);
    let events = tick(&mut s, &push(side, true), 0);
    assert!(events.contains(&("noise", 0, 0)), "{events:?}");
    for t in 1..4 {
        assert!(tick(&mut s, &Inputs::default(), t).is_empty());
    }
    assert_eq!(s.player.at, s.maze.step(0, side).unwrap());
    assert_eq!(s.ring.map(|r| r.0), Some(0));
    let mut walk = fresh(serde_json::json!({"wanderers": 0}));
    assert!(tick(&mut walk, &push(side, false), 0).is_empty());
}

#[test]
fn a_noise_pulls_a_wanderer_in_range_and_not_one_outside_it() {
    let mut s = fresh(serde_json::json!({"wanderers": 2, "noise": 6}));
    let d = s.maze.distances(&[0]);
    let near = (0..s.maze.cells()).find(|&c| d[c] == 5).unwrap();
    let far = (0..s.maze.cells()).find(|&c| d[c] == 9).unwrap();
    s.wanderers[0].mover = Mover::new(near);
    s.wanderers[1].mover = Mover::new(far);
    let run = push(open_side(&s, 0), true);
    let events = tick(&mut s, &run, 0);
    assert!(events.contains(&("heard", 0, 0)), "{events:?}");
    assert!(!events.iter().any(|e| e == &("heard", 1, 0)), "{events:?}");
    assert_eq!(s.wanderers[0].target, Some(0));
    assert_eq!(s.wanderers[1].target, None);
    // The pulled wanderer walks the shortest path to the noise, one cell every 14 ticks.
    let mut t = 1;
    while s.wanderers[0].target.is_some() {
        let before = s.maze.distances(&[0])[s.wanderers[0].mover.at];
        for _ in 0..14 {
            tick(&mut s, &Inputs::default(), t);
            t += 1;
        }
        let after = s.maze.distances(&[0])[s.wanderers[0].mover.at];
        if s.phase != Phase::Playing {
            break;
        }
        assert_eq!(after + 1, before);
    }
}

#[test]
fn the_lantern_lights_cells_by_maze_distance_and_they_are_remembered() {
    let mut s = fresh(serde_json::json!({"wanderers": 0, "light": 3}));
    let d = s.maze.distances(&[0]);
    let l = lit(&s);
    for c in 0..s.maze.cells() {
        assert_eq!(l[c], d[c] <= 3, "cell {c}");
    }
    assert_eq!(s.seen, l, "the start is seen at once");
    let to_exit = s.maze.distances(&[s.exit]);
    for t in 0..200 {
        if s.phase != Phase::Playing {
            break;
        }
        let at = s.player.at;
        let side = SIDES
            .into_iter()
            .find(|&d| s.maze.step(at, d).is_some_and(|n| to_exit[n] < to_exit[at]))
            .unwrap();
        tick(&mut s, &push(side, false), t);
    }
    assert!(!lit(&s)[0], "the start is out of the light");
    assert!(s.seen[0], "the start stays remembered");
    assert!(s.seen.iter().filter(|&&b| b).count() > l.iter().filter(|&&b| b).count());
}

#[test]
fn a_catch_ends_the_run_and_start_restarts_it() {
    let mut s = fresh(serde_json::json!({"wanderers": 1}));
    let next = s.maze.step(0, open_side(&s, 0)).unwrap();
    s.wanderers[0].mover = Mover::new(next);
    s.wanderers[0].target = Some(0);
    let mut caught = Vec::new();
    for t in 0..40 {
        caught.extend(tick(&mut s, &Inputs::default(), t));
    }
    assert!(matches!(s.phase, Phase::Caught { by: 0 }), "{:?}", s.phase);
    assert!(caught.iter().any(|e| e.0 == "caught"), "{caught:?}");
    let frozen = s.ticks;
    tick(&mut s, &push(EAST, false), 50);
    assert_eq!(s.ticks, frozen);
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    tick(&mut s, &start, 51);
    let again = fresh(serde_json::json!({"wanderers": 1}));
    assert_eq!(
        (s.phase, s.ticks, &s.wanderers),
        (Phase::Playing, 0, &again.wanderers)
    );
}

#[test]
fn reaching_the_exit_ends_the_run_with_the_tick_count() {
    let mut s = fresh(serde_json::json!({"wanderers": 0}));
    let side = open_side(&s, s.exit);
    let before = s.maze.step(s.exit, side).unwrap();
    s.player = Mover::new(before);
    let back = SIDES
        .into_iter()
        .find(|&d| s.maze.step(before, d) == Some(s.exit));
    let mut events = Vec::new();
    for t in 0..8 {
        events.extend(tick(&mut s, &push(back.unwrap(), false), t));
    }
    assert_eq!(s.phase, Phase::Escaped);
    assert_eq!(events, vec![("escaped", 0, 8)]);
}

#[test]
fn the_bot_walks_the_shortest_path_to_the_exit_when_alone() {
    let mut s = fresh(serde_json::json!({"wanderers": 0, "bot": true}));
    let d = s.maze.distances(&[s.exit])[0];
    for t in 0..10_000 {
        tick(&mut s, &Inputs::default(), t);
        if s.phase != Phase::Playing {
            break;
        }
    }
    assert_eq!((s.phase, s.ticks), (Phase::Escaped, d * 8));
}

#[test]
fn the_bot_steps_back_from_a_visible_wanderer_ahead() {
    let mut s = fresh(serde_json::json!({"wanderers": 1, "bot": true}));
    let to_exit = s.maze.distances(&[s.exit]);
    let ahead = s
        .maze
        .exits(0)
        .find(|&n| to_exit[n] + 1 == to_exit[0])
        .unwrap();
    s.wanderers[0].mover = Mover::new(ahead);
    let next = lantern::bot::next_cell(&s);
    assert_ne!(next, Some(ahead));
    s.wanderers[0].mover = Mover::new(s.exit);
    assert_eq!(lantern::bot::next_cell(&s), Some(ahead));
}

#[test]
fn a_bot_run_is_reproducible_and_its_replay_verifies() {
    let run = || {
        let mut session =
            Session::<Lantern>::new(config(serde_json::json!({"bot": true})), 1, 100).unwrap();
        let hashes: Vec<_> = (0..3000)
            .map(|_| session.step(&Inputs::default()))
            .collect();
        (session, hashes)
    };
    let (a, ha) = run();
    let (_, hb) = run();
    assert_eq!(ha, hb);
    assert_ne!(
        a.state().phase,
        Phase::Playing,
        "the bot run ends in 3000 ticks"
    );
    assert_eq!(verify::<Lantern>(&a.record()).unwrap(), None);
}
