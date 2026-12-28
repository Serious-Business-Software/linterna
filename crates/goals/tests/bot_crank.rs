//! A bot works every input of a handheld with a crank: the direction pad, both buttons, the menu button, and the crank
//! turned, pointed and folded away (contract rules 6 and 8).

use fixed::Rng;
use game::crank::Crank;
use game::{ConfigError, Game, Inputs, PlayerInput, StateHasher, TickCtx, buttons};
use goals::crank::Handle;
use goals::{Bot, CrankIntent, GoalsFile, Hands, Intent, ResolvedFile, SkillProfile, Skilled};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

fn crank(angle: u16, change: i16, docked: bool) -> Crank {
    Crank {
        angle,
        change,
        docked,
    }
}

fn turning(by: i16) -> Intent {
    Intent {
        crank: CrankIntent::Turn(by),
        ..Intent::default()
    }
}

fn pointing(angle: u16) -> Intent {
    Intent {
        crank: CrankIntent::Point { angle, speed: 900 },
        ..Intent::default()
    }
}

#[test]
fn the_handle_turns_points_and_folds_away() {
    let mut handle = Handle::default();
    assert_eq!(
        handle.step(CrankIntent::default()),
        crank(0, 0, false),
        "out and still"
    );
    assert_eq!(
        handle.step(CrankIntent::Turn(-500)),
        crank(35_500, -500, false)
    );
    assert_eq!(handle.step(CrankIntent::Turn(700)), crank(200, 700, false));
    assert_eq!(handle.step(CrankIntent::Dock), crank(200, 0, true));
    assert_eq!(handle.step(CrankIntent::Turn(100)), crank(300, 100, false));
    // The same limit as a device's reading.
    assert_eq!(handle.step(CrankIntent::Turn(i16::MIN)).change, -i16::MAX);
}

#[test]
fn pointing_goes_the_short_way_and_stops_there() {
    let mut handle = Handle::default();
    let to = CrankIntent::Point {
        angle: 35_000,
        speed: 600,
    };
    assert_eq!(handle.step(to), crank(35_400, -600, false));
    assert_eq!(handle.step(to), crank(35_000, -400, false));
    assert_eq!(handle.step(to), crank(35_000, 0, false));
    // An angle past one turn is the same place on the circle.
    let past = CrankIntent::Point {
        angle: 36_100,
        speed: u16::MAX,
    };
    assert_eq!(handle.step(past), crank(100, 1_100, false));
}

fn profile(reaction: u32, aim_error_deg: u32, hands: Hands) -> SkillProfile {
    SkillProfile {
        reaction_ms: [reaction; 2],
        aim_error_deg,
        hands,
        ..SkillProfile::perfect()
    }
}

#[test]
fn reaction_delays_the_crank() {
    let mut skilled = Skilled::new(&profile(2, 0, Hands::Both), 1000, Rng::with_stream(1, 4));
    let played: Vec<_> = (0..4).map(|t| skilled.play(t, turning(300))).collect();
    let still = Intent::default();
    assert_eq!(played, [still, still, turning(300), turning(300)]);
}

#[test]
fn aim_error_moves_where_the_handle_points_once_a_change() {
    let mut skilled = Skilled::new(&profile(0, 10, Hands::Both), 1000, Rng::with_stream(5, 4));
    let mut missed = 0;
    for t in 0..400u32 {
        // Each place is held for four ticks, near straight up where the angle wraps.
        let want = if t / 4 % 2 == 0 { 100 } else { 18_000 };
        let CrankIntent::Point { angle, speed } = skilled.play(t, pointing(want)).crank else {
            panic!("still pointing");
        };
        assert_eq!(speed, 900);
        let off = (i32::from(angle) - i32::from(want) + 18_000).rem_euclid(36_000) - 18_000;
        assert!(off.abs() <= 1_000, "{off} at {t}");
        assert!(angle < Crank::TURN);
        missed += u32::from(off != 0);
    }
    assert!(missed > 200, "{missed}");
    // Two draws for each of the hundred changes, and none for a steady turn.
    assert_eq!(skilled.rng().draws(), 200);
    skilled.play(400, turning(300));
    assert_eq!(skilled.rng().draws(), 200);
}

#[test]
fn one_hand_works_one_thing_at_a_time() {
    let hand = |axis, one_at_a_time| Hands::One {
        buttons: buttons::ACTION,
        axis,
        one_at_a_time,
    };
    let all = Intent {
        player: PlayerInput {
            axis: [1, 0],
            buttons: buttons::ACTION,
        },
        ..turning(300)
    };
    let new = |hands| Skilled::new(&profile(0, 0, hands), 1000, Rng::with_stream(1, 4));

    // A hand that reaches only buttons lets the handle be.
    let played = new(hand(false, false)).play(0, all);
    assert_eq!(played.crank, CrankIntent::default());
    assert_eq!(played.player.buttons, buttons::ACTION);

    // Reaching everything at once is fine without `one_at_a_time`.
    assert_eq!(new(hand(true, false)).play(0, all), all);

    // Otherwise the hand goes to what changed, buttons first.
    let mut skilled = new(hand(true, true));
    assert_eq!(skilled.play(0, turning(300)), turning(300));
    let pressed = Intent {
        player: PlayerInput {
            axis: [0, 0],
            buttons: buttons::ACTION,
        },
        ..turning(300)
    };
    let played = skilled.play(1, pressed);
    assert_eq!(played.player.buttons, buttons::ACTION);
    assert_eq!(played.crank, CrankIntent::default());
    let faster = Intent {
        crank: CrankIntent::Turn(400),
        ..pressed
    };
    assert_eq!(skilled.play(2, faster), turning(400));

    // The crank and the stick both changing keeps the crank, and folding it away takes no hand after that.
    let both = Intent {
        player: PlayerInput {
            axis: [1, 0],
            buttons: 0,
        },
        ..turning(300)
    };
    assert_eq!(new(hand(true, true)).play(0, both), turning(300));
    let docked = Intent {
        crank: CrankIntent::Dock,
        ..both
    };
    assert_eq!(new(hand(true, true)).play(0, docked), docked);
}

/// Adds up what it is given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Seen {
    ticks: u32,
    angle: u16,
    turned: i32,
    docked: u32,
    without: u32,
    buttons: u16,
}

fn see(state: &mut Seen, inputs: &Inputs) {
    state.ticks += 1;
    state.buttons |= inputs.players[0].buttons;
    match inputs.crank {
        Some(crank) => {
            state.angle = crank.angle;
            state.turned += i32::from(crank.change);
            state.docked += u32::from(crank.docked);
        }
        None => state.without += 1,
    }
}

fn hash_seen(state: &Seen, h: &mut StateHasher) {
    h.write_u32(state.ticks);
    h.write_u32(u32::from(state.angle));
    h.write_u32(state.turned as u32);
    h.write_u32(state.docked);
    h.write_u32(state.without);
    h.write_u32(u32::from(state.buttons));
}

struct Reel;

impl Game for Reel {
    const NAME: &'static str = "reel";
    const TICK_RATE: u32 = 50;
    const CRANK: bool = true;
    type Config = ();
    type State = Seen;

    fn init(_: &(), _: u32) -> Result<Seen, ConfigError> {
        Ok(Seen::default())
    }

    fn tick(state: &mut Seen, inputs: &Inputs, _: &mut TickCtx) {
        see(state, inputs);
    }

    fn hash(state: &Seen, h: &mut StateHasher) {
        hash_seen(state, h);
    }
}

/// The same without a crank.
struct NoReel;

impl Game for NoReel {
    const NAME: &'static str = "reel";
    const TICK_RATE: u32 = 50;
    type Config = ();
    type State = Seen;

    fn init(_: &(), _: u32) -> Result<Seen, ConfigError> {
        Ok(Seen::default())
    }

    fn tick(state: &mut Seen, inputs: &Inputs, _: &mut TickCtx) {
        see(state, inputs);
    }

    fn hash(state: &Seen, h: &mut StateHasher) {
        hash_seen(state, h);
    }
}

/// Player one reels ten ticks, points the handle down, then folds it away, pressing everything. Anyone else turns the
/// other way.
struct Angler(u8);

impl<G: Game<State = Seen, Config = ()>> Bot<G> for Angler {
    fn start(_: &(), _: &Seen, slot: u8) -> Angler {
        Angler(slot)
    }

    fn intent(&mut self, state: &Seen, _: u32, _: &mut Rng) -> Intent {
        if self.0 != 0 {
            return turning(-100);
        }
        Intent {
            player: PlayerInput {
                axis: [0, 0],
                buttons: buttons::ACTION | buttons::SECONDARY | buttons::START,
            },
            aim: None,
            crank: match state.ticks {
                0..10 => CrankIntent::Turn(1_000),
                10..30 => CrankIntent::Point {
                    angle: 18_000,
                    speed: 900,
                },
                _ => CrankIntent::Dock,
            },
        }
    }
}

fn file(slots: Value) -> ResolvedFile {
    let file: GoalsFile = serde_json::from_value(json!({
        "version": 1,
        "game": "reel",
        "seed": 3,
        "players": slots,
        "profiles": { "p": "perfect" },
        "run": { "stops": ["run_end"], "max_seconds": 1 },
        "metrics": { "t": { "time_to": { "event": { "kind": "never" } } } },
        "goals": [{ "name": "g", "profile": "p", "metric": "t", "stat": { "percentile": 50 },
                    "target": { "at_most": 1 }, "unit": "seconds" }]
    }))
    .unwrap();
    goals::resolve(file, 50, Value::Null, &|_| Ok(())).unwrap()
}

#[test]
fn a_run_turns_the_crank_of_player_one_and_replays() {
    let file = file(json!([{ "slot": 1, "bot": "angler" }, { "slot": 0, "bot": "angler" }]));
    let mut last = Seen::default();
    let outcome = goals::play::<Reel, Angler>(&file, &Value::Null, 0, 0, true, &mut |s, _| {
        last = s.state().clone();
        Ok(())
    })
    .unwrap();
    let want = Seen {
        ticks: 50,
        angle: 18_000,
        turned: 18_000,
        docked: 20,
        without: 0,
        buttons: buttons::ACTION | buttons::SECONDARY | buttons::START,
    };
    assert_eq!(last, want);

    let replay = outcome.replay.unwrap();
    let text = serde_json::to_string(&replay).unwrap();
    assert!(text.contains("\"crank\""), "the replay keeps the crank");
}

#[test]
fn a_game_without_a_crank_is_given_none() {
    let file = file(json!([{ "slot": 0, "bot": "angler" }]));
    let mut last = Seen::default();
    goals::play::<NoReel, Angler>(&file, &Value::Null, 0, 0, false, &mut |s, inputs| {
        assert_eq!(inputs.crank, None);
        last = s.state().clone();
        Ok(())
    })
    .unwrap();
    assert_eq!((last.without, last.turned), (50, 0));
}

#[test]
fn a_crank_nobody_holds_is_out_and_still() {
    let file = file(json!([{ "slot": 1, "bot": "angler" }]));
    goals::play::<Reel, Angler>(&file, &Value::Null, 0, 0, false, &mut |_, inputs| {
        assert_eq!(inputs.crank, Some(crank(0, 0, false)));
        Ok(())
    })
    .unwrap();
}
