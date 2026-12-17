//! DG-3a1: the Corridor test game, its bot and the seed streams (contract rules 4, 9 and the conformance tests'
//! "Corridor").

use fixed::{Rng, rand};
use game::session::Session;
use game::{Game, Inputs, PlayerInput, buttons};
use goals::conformance::{Corridor, CorridorBot, CorridorConfig};
use goals::{Bot, STREAM_BOT, STREAM_GAME, STREAM_SAMPLE, bot_seed, game_seed};

fn walk(window: u32, seed: u32, press: impl Fn(i32) -> bool) -> Session<Corridor> {
    let config = CorridorConfig {
        window,
        ..CorridorConfig::default()
    };
    let mut session = Session::<Corridor>::new(config, seed, 60).unwrap();
    for _ in 0..600 {
        let d = goals::conformance::corridor::distance(session.state()).unwrap_or(i32::MAX);
        let mut inputs = Inputs::default();
        inputs.players[0] = PlayerInput {
            axis: [1, 0],
            buttons: if press(d) { buttons::ACTION } else { 0 },
        };
        session.step(&inputs);
        if Corridor::run_end(session.state()).is_some() {
            break;
        }
    }
    session
}

#[test]
fn the_bot_clears_and_a_late_jump_dies() {
    for seed in [1, 2, 3, 99] {
        let config = CorridorConfig::default();
        let mut session = Session::<Corridor>::new(config.clone(), seed, 60).unwrap();
        let mut bot = CorridorBot::start(&config, session.state(), 0);
        let mut rng = Rng::with_stream(5, 0);
        let mut cleared = None;
        for tick in 0..600 {
            let intent = bot.intent(session.state(), tick, &mut rng);
            let mut inputs = Inputs::default();
            inputs.players[0] = intent.player;
            session.step(&inputs);
            if session.events().iter().any(|e| e.kind == "cleared") {
                cleared = Some(session.tick_index());
                break;
            }
        }
        assert_eq!(cleared, Some(500), "seed {seed}");
        assert!(!session.state().hazards.is_empty());
        assert_eq!(
            session.state().jumps as usize,
            session.state().hazards.len()
        );
        assert_eq!(session.state().pos, [1000, 0]);

        // Pressing only at the last moment works; never pressing dies at the first hazard with its kind.
        let late = walk(12, seed, |d| d <= 2);
        assert!(late.state().cleared);
        let never = walk(12, seed, |_| false);
        assert!(never.state().dead);
        let died = never.events().iter().find(|e| e.kind == "died").unwrap();
        assert_eq!(died.value, never.state().hazards[0].1);
        assert!(never.event_positions().contains_key(&0));
        // Pressing too early does not count.
        let early = walk(4, seed, |d| d > 8 && d <= 24);
        assert!(early.state().dead);
    }
    assert!(
        Session::<Corridor>::new(
            CorridorConfig {
                window: 0,
                ..CorridorConfig::default()
            },
            1,
            60
        )
        .is_err()
    );
}

#[test]
fn seeds_follow_their_streams() {
    assert_eq!(STREAM_GAME, 0x474F_0001);
    assert_eq!(STREAM_BOT, 0x474F_0002);
    assert_eq!(STREAM_SAMPLE, 0x474F_0003);
    for run in [0, 1, 5, 1_000_000] {
        assert_eq!(game_seed(9, run), rand(9, run, 0, STREAM_GAME));
        for slot in 0..4 {
            assert_eq!(
                bot_seed(9, run, slot),
                rand(9, run, u32::from(slot), STREAM_BOT)
            );
        }
    }
    assert_ne!(game_seed(9, 0), game_seed(10, 0));
}

#[test]
fn a_panic_seed_panics() {
    let config = CorridorConfig {
        panic_seeds: vec![77],
        ..CorridorConfig::default()
    };
    let mut ok = Session::<Corridor>::new(config.clone(), 76, 60).unwrap();
    let mut bad = Session::<Corridor>::new(config, 77, 60).unwrap();
    for _ in 0..10 {
        ok.step(&Inputs::default());
    }
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for _ in 0..10 {
            bad.step(&Inputs::default());
        }
    }));
    assert!(caught.is_err());
}
