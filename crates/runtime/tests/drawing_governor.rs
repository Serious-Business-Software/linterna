//! Heat and power saving lower what is drawn at once, and it comes back slowly enough not to swing.

use game::Game;
use game::drawing::{DetailChoice, Drawing, FrameRate};
use game::render::Detail;
use game::shell::Shell;
use runtime::drawing::{Forced, Governor};
use runtime::power::{Heat, PowerState};

const SECOND: u64 = 1_000_000_000;

fn state(heat: Heat) -> PowerState {
    PowerState {
        heat,
        saving: false,
    }
}

/// `seconds` of play in `heat`, asked once a second like a device is.
fn play(governor: &mut Governor, heat: Heat, seconds: u32) {
    for _ in 0..seconds {
        governor.advance(state(heat), SECOND);
    }
}

fn now(governor: &Governor) -> (Detail, u32) {
    (governor.detail(), governor.hz(FrameRate::Fastest, 120))
}

#[test]
fn a_warm_phone_is_not_limited() {
    let mut g = Governor::default();
    play(&mut g, Heat::Warm, 3_600);
    assert_eq!(now(&g), (Detail::Full, 120));
}

#[test]
fn a_hot_phone_goes_down_at_once_and_then_every_fifteen_seconds() {
    let mut g = Governor::default();
    play(&mut g, Heat::Hot, 1);
    assert_eq!(now(&g), (Detail::High, 60));
    play(&mut g, Heat::Hot, 14);
    assert_eq!(g.detail(), Detail::High);
    play(&mut g, Heat::Hot, 1);
    assert_eq!(g.detail(), Detail::Medium);
    play(&mut g, Heat::Hot, 600);
    assert_eq!(now(&g), (Detail::Medium, 60));
}

#[test]
fn a_state_that_flickers_takes_one_step() {
    let mut g = Governor::default();
    for _ in 0..7 {
        play(&mut g, Heat::Hot, 1);
        play(&mut g, Heat::Warm, 1);
    }
    assert_eq!(g.detail(), Detail::High);
}

#[test]
fn critical_goes_to_the_bottom_and_climbs_back_a_step_a_minute() {
    let mut g = Governor::default();
    play(&mut g, Heat::Critical, 1);
    assert_eq!(now(&g), (Detail::Low, 30));
    play(&mut g, Heat::Hot, 300);
    assert_eq!(now(&g), (Detail::Low, 30), "still hot");
    play(&mut g, Heat::Critical, 1);
    play(&mut g, Heat::Warm, 59);
    assert_eq!(now(&g), (Detail::Low, 30));
    play(&mut g, Heat::Warm, 1);
    assert_eq!(now(&g), (Detail::Medium, 60));
    play(&mut g, Heat::Cool, 60);
    assert_eq!(now(&g), (Detail::High, 120));
    play(&mut g, Heat::Cool, 60);
    assert_eq!(now(&g), (Detail::Full, 120));
}

/// How many seconds of warm play until the level goes up.
fn wait(g: &mut Governor) -> u32 {
    let before = g.detail();
    (1..)
        .find(|_| {
            play(g, Heat::Warm, 1);
            g.detail() != before
        })
        .unwrap()
}

#[test]
fn a_scene_that_just_overheats_the_phone_waits_longer_each_time() {
    let mut g = Governor::default();
    play(&mut g, Heat::Hot, 1);
    let mut waits = Vec::new();
    for _ in 0..6 {
        waits.push(wait(&mut g));
        // Full detail is too much again after three minutes.
        play(&mut g, Heat::Warm, 180);
        play(&mut g, Heat::Hot, 1);
    }
    assert_eq!(waits, [60, 120, 240, 480, 480, 480]);
    // Ten minutes at full detail without heat, and the next time starts afresh.
    wait(&mut g);
    play(&mut g, Heat::Warm, 600);
    play(&mut g, Heat::Hot, 1);
    assert_eq!(wait(&mut g), 60);
}

#[test]
fn a_phone_that_cooled_in_a_pocket_starts_at_its_best() {
    let mut g = Governor::default();
    play(&mut g, Heat::Critical, 1);
    g.advance(state(Heat::Cool), 20 * 60 * SECOND);
    assert_eq!(now(&g), (Detail::Full, 120));
    play(&mut g, Heat::Critical, 1);
    g.advance(state(Heat::Hot), 20 * 60 * SECOND);
    assert_eq!(now(&g), (Detail::Low, 30));
}

#[test]
fn power_saving_follows_its_switch_and_keeps_the_heats_limit() {
    let mut g = Governor::default();
    let saving = |heat| PowerState { heat, saving: true };
    g.advance(saving(Heat::Cool), SECOND);
    assert_eq!(now(&g), (Detail::High, 60));
    g.advance(state(Heat::Cool), SECOND);
    assert_eq!(now(&g), (Detail::Full, 120));
    g.advance(saving(Heat::Critical), SECOND);
    assert_eq!(now(&g), (Detail::Low, 30));
}

#[test]
fn a_game_draws_at_sixty_unless_it_asks_for_more() {
    let g = Governor::default();
    assert_eq!(g.hz(FrameRate::default(), 120), 60);
    assert_eq!(g.hz(FrameRate::Fastest, 90), 90);
    assert_eq!(g.hz(FrameRate::Fastest, 60), 60);
}

#[test]
fn the_games_choice_and_the_environment_count() {
    let mut g = Governor::default();
    play(&mut g, Heat::Hot, 1);
    let level = |detail| {
        let drawing = Drawing {
            detail,
            ..Drawing::default()
        };
        Forced::default().detail(drawing, &g)
    };
    assert_eq!(level(DetailChoice::Auto), Detail::High);
    assert_eq!(level(DetailChoice::AtMost(Detail::Full)), Detail::High);
    assert_eq!(level(DetailChoice::AtMost(Detail::Low)), Detail::Low);
    assert_eq!(level(DetailChoice::Always(Detail::Full)), Detail::Full);
    let forced = Forced::from_env(|key| match key {
        "LINTERNA_DETAIL" => Some("medium".into()),
        "LINTERNA_FRAME_RATE" => Some("120".into()),
        _ => None,
    });
    let asked = Drawing::default();
    assert_eq!(forced.detail(asked, &g), Detail::Medium);
    assert_eq!(forced.hz(asked, &g, 120), 120);
    let nonsense = Forced::from_env(|_| Some("very".into()));
    assert_eq!(nonsense, Forced::default());
}

/// A game with a graphics setting in its state.
struct Picky;

impl Game for Picky {
    type Config = ();
    type State = Settings;
    const NAME: &'static str = "picky";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<Settings, game::ConfigError> {
        Ok(Settings { low: true })
    }
    fn tick(_: &mut Settings, _: &game::Inputs, _: &mut game::TickCtx) {}
    fn hash(state: &Settings, h: &mut game::StateHasher) {
        h.write_u32(state.low.into());
    }
    fn drawing(state: &Settings) -> Drawing {
        Drawing {
            detail: match state.low {
                true => DetailChoice::AtMost(Detail::Low),
                false => DetailChoice::Auto,
            },
            frame_rate: FrameRate::Fastest,
        }
    }
}

#[derive(Clone, Debug, serde::Serialize)]
struct Settings {
    low: bool,
}

#[test]
fn the_shell_passes_the_games_choice_on() {
    let inner = Picky::init(&(), 1).unwrap();
    let shell = Shell::<Picky>::init(&(), 1).unwrap();
    assert_eq!(Shell::<Picky>::drawing(&shell), Picky::drawing(&inner));
}
