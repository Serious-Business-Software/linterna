//! `linterna::play(..).social(backend)` sends what a game reports to the player's platform, keeps what could not be
//! sent beside the device's own record, and gives nothing to a game that did not ask.

use linterna::game::progress::{Achievement, ScoreTable};
use linterna::prelude::*;
use linterna::services::ServiceHost;
use linterna::social::{Social, TestSocial};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static GOALS: [Achievement; 1] = [Achievement::new("first_win", "First win", "")];
static TABLES: [ScoreTable; 1] = [ScoreTable::new("points", "Points", 5)];

/// Wins and scores on its third tick.
struct Race<const ASKS: bool>;

impl<const ASKS: bool> Game for Race<ASKS> {
    type Config = ();
    type State = (Social, u32);
    const NAME: &'static str = "race";
    const TICK_RATE: u32 = 60;
    const SOCIAL: bool = ASKS;

    fn init(_: &(), _: u32) -> Result<Self::State, ConfigError> {
        Ok(Default::default())
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.0.update(inputs);
        state.1 += 1;
        if state.1 == 3 {
            ctx.unlock(0);
            ctx.submit_score(0, 50);
        }
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        state.0.hash_into(h);
        h.write_u32(state.1);
    }

    fn draw(_: &Self::State, _: &mut DrawList) {}

    fn view(_: &Self::State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn achievements() -> &'static [Achievement] {
        &GOALS
    }

    fn score_tables() -> &'static [ScoreTable] {
        &TABLES
    }
}

/// Plays as a window would and returns what the game knows of the platform.
fn play(services: &mut ServiceHost, ticks: u32) -> Social {
    let mut session = Session::<Race<true>>::new((), 1, 60).unwrap();
    services.restarted();
    for tick in 0..u64::from(ticks) {
        session.step(&Inputs {
            signal: services.next(1_000_000 + tick * 16),
            ..Inputs::default()
        });
        services.events(session.events(), 1_000_000 + tick * 16);
    }
    session.state().0.clone()
}

fn folder() -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("linterna-play-social-{}-{n}", std::process::id()))
}

fn hosted(platform: &TestSocial, folder: &std::path::Path) -> ServiceHost {
    linterna::play::<Race<true>>(())
        .progress_saves(Some(folder.to_path_buf()))
        .social(platform.clone())
        .take_services()
        .unwrap()
}

#[test]
fn what_was_earned_offline_arrives_after_a_restart() {
    let folder = folder();
    let platform = TestSocial::new(&GOALS, &TABLES);
    platform.player_is(Some("Ann"));
    platform.offline(true);
    assert!(play(&mut hosted(&platform, &folder), 20).signed_in());
    assert_eq!(platform.score("Ann", "points"), None);
    platform.offline(false);
    let mut services = hosted(&platform, &folder);
    for _ in 0..10 {
        // Too short to earn anything again.
        play(&mut services, 2);
    }
    assert_eq!(platform.achievement("Ann", "first_win"), Some((1, true)));
    assert_eq!(platform.score("Ann", "points"), Some(50));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_game_that_does_not_ask_has_no_service() {
    let platform = TestSocial::new(&GOALS, &TABLES);
    let mut play = linterna::play::<Race<false>>(())
        .progress_saves(None)
        .social(platform);
    assert!(play.take_services().is_none());
}

/// A game's own optimized build has no pretend platform. These tests turn on `test-social`, so they have it either way.
#[test]
fn a_test_build_on_a_desktop_has_the_pretend_platform() {
    let platform = linterna::social::on_device::<Race<true>>();
    let id = linterna::social::SocialBackend::id(&platform);
    assert_eq!(id, "test");
}
