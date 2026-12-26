//! The level of 3D detail a game asks for is the one drawn, and it changes nothing in the game.

use fixed::hash::StateHash;
use game::drawing::{DetailChoice, Drawing, FrameRate};
use game::render::Detail;
use game::session::Session;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use runtime::clock::TickClock;
use runtime::drawing::Governor;
use runtime::power::{Heat, PowerState};
use runtime::speed_test::SpeedTest;
use runtime::speed_test::headless::run;

/// One section for each graphics setting a player could choose.
struct Menu;

const CHOICES: [DetailChoice; 3] = [
    DetailChoice::Auto,
    DetailChoice::AtMost(Detail::Medium),
    DetailChoice::Always(Detail::Low),
];
const EACH: u32 = 15;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Ticks(u32);

impl Game for Menu {
    const NAME: &'static str = "menu";
    const TICK_RATE: u32 = 60;
    type Config = ();
    type State = Ticks;

    fn init(_: &(), _: u32) -> Result<Ticks, ConfigError> {
        Ok(Ticks(0))
    }

    fn tick(state: &mut Ticks, _: &Inputs, ctx: &mut TickCtx) {
        match state.0 / EACH {
            n if !state.0.is_multiple_of(EACH) || n > 3 => {}
            3 => ctx.speed_done(),
            n => ctx.speed_section(n),
        }
        state.0 += 1;
    }

    fn hash(state: &Ticks, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn drawing(state: &Ticks) -> Drawing {
        let section = (state.0.saturating_sub(1) / EACH) as usize;
        Drawing {
            detail: CHOICES[section.min(2)],
            ..Drawing::default()
        }
    }
}

#[test]
fn a_games_choice_is_what_the_renderer_draws() {
    let session = || Session::<Menu>::from_json(serde_json::json!(null), 1, 60).expect("a session");
    let (mut measured, mut plain) = (session(), session());
    let test = SpeedTest {
        sections: &["auto", "at most", "always"],
        file: None,
    };
    let report = run::<Menu>(&mut measured, test, [64, 32], 1, 200).expect("it draws");
    let drawn: Vec<&str> = report.sections.iter().map(|s| s.drawn.as_str()).collect();
    assert_eq!(drawn, ["full", "medium", "low"]);
    for _ in 0..measured.tick_index() {
        plain.step(&Inputs::default());
    }
    assert_eq!(measured.hash(), plain.hash());
}

/// A game that moves with its inputs, and asks for the fastest frame rate or the standard one.
struct Walk<const FAST: bool>;

impl<const FAST: bool> Game for Walk<FAST> {
    const NAME: &'static str = "walk";
    const TICK_RATE: u32 = 60;
    type Config = ();
    type State = Ticks;

    fn init(_: &(), _: u32) -> Result<Ticks, ConfigError> {
        Ok(Ticks(0))
    }

    fn tick(state: &mut Ticks, inputs: &Inputs, _: &mut TickCtx) {
        state.0 = state
            .0
            .wrapping_mul(31)
            .wrapping_add(1 + u32::from(inputs.players[0].buttons));
    }

    fn hash(state: &Ticks, h: &mut StateHasher) {
        h.write_u32(state.0);
    }

    fn drawing(_: &Ticks) -> Drawing {
        Drawing {
            frame_rate: match FAST {
                true => FrameRate::Fastest,
                false => FrameRate::Standard,
            },
            ..Drawing::default()
        }
    }
}

/// Two seconds of play on a 120 Hz phone in `power`, paced and lowered as its window would be: the frames a second and
/// the detail at the end, the ticks run, and the hash after each.
fn two_seconds<const FAST: bool>(power: PowerState) -> (u32, Detail, Vec<StateHash>) {
    let mut session =
        Session::<Walk<FAST>>::from_json(serde_json::json!(null), 1, 60).expect("a session");
    let (mut governor, mut clock) = (Governor::default(), TickClock::new(60));
    let (mut played, mut hashes) = (0, Vec::new());
    loop {
        governor.advance(power, 0);
        let drawing = Walk::<FAST>::drawing(session.state());
        let hz = governor.hz(drawing.frame_rate, 120);
        // Rounded up, so that the last tick is not a hair away at the end.
        let elapsed = 1_000_000_000_u64.div_ceil(u64::from(hz));
        for _ in 0..clock.advance(elapsed).0 {
            let mut inputs = Inputs::default();
            inputs.players[0].buttons = (hashes.len() / 7 % 2) as u16;
            session.step(&inputs);
            hashes.push(session.hash());
        }
        governor.advance(power, elapsed);
        played += elapsed;
        if played >= 2_000_000_000 {
            return (hz, drawing.detail.level(governor.detail()), hashes);
        }
    }
}

#[test]
fn heat_power_saving_and_frame_rate_change_the_picture_and_not_the_game() {
    let (mut rates, mut details, mut games) = (Vec::new(), Vec::new(), Vec::new());
    for heat in [Heat::Cool, Heat::Warm, Heat::Hot, Heat::Critical] {
        for saving in [false, true] {
            let power = PowerState { heat, saving };
            for (hz, detail, hashes) in [two_seconds::<false>(power), two_seconds::<true>(power)] {
                rates.push(hz);
                details.push(detail);
                games.push(hashes);
            }
        }
    }
    assert!(
        [30, 60, 120].iter().all(|hz| rates.contains(hz)),
        "{rates:?}"
    );
    let drawn = [Detail::Full, Detail::High, Detail::Low];
    assert!(drawn.iter().all(|d| details.contains(d)), "{details:?}");
    assert_eq!(games[0].len(), 120);
    assert!(games.iter().all(|hashes| *hashes == games[0]));
}
