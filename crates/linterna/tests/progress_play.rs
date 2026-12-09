//! A game built on the facade declares achievements and score tables, and `linterna::play` keeps them in the
//! device's data folder unless told otherwise (Q-8). Reporting them never changes a hash.

use linterna::game::Shell;
use linterna::game::progress::{Achievement, ScoreTable};
use linterna::prelude::*;

struct Coins;

static ACHIEVEMENTS: [Achievement; 1] =
    [Achievement::new("rich", "Rich", "Collect 10 coins.").target(10)];
static TABLES: [ScoreTable; 1] = [ScoreTable::new("coins", "Most coins", 5)];

impl Game for Coins {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "coins";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(coins: &mut u32, _: &Inputs, ctx: &mut TickCtx) {
        *coins += 1;
        ctx.progress(0, *coins);
        if coins.is_multiple_of(4) {
            ctx.submit_score(0, *coins as i32);
        }
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }

    fn achievements() -> &'static [Achievement] {
        &ACHIEVEMENTS
    }

    fn score_tables() -> &'static [ScoreTable] {
        &TABLES
    }
}

#[test]
fn play_keeps_progress_in_the_data_folder_by_default() {
    let play = linterna::play::<Coins>(0);
    let expected = linterna::data_dir("coins").map(|dir| dir.join("saves"));
    assert_eq!(play.progress_dir(), expected.as_deref());
    let elsewhere = std::path::PathBuf::from("somewhere/saves");
    let play = play.progress_saves(Some(elsewhere.clone()));
    assert_eq!(play.progress_dir(), Some(elsewhere.as_path()));
    assert_eq!(play.progress_saves(None).progress_dir(), None);
    assert_eq!(
        <Shell<Coins> as Game>::achievements(),
        &ACHIEVEMENTS,
        "the shell forwards the lists"
    );
    assert_eq!(<Shell<Coins> as Game>::score_tables(), &TABLES);
}

#[test]
fn reports_are_events_and_leave_the_hash_alone() {
    let mut session = Session::<Coins>::new(0, 1, 60).unwrap();
    let mut reports = 0;
    for _ in 0..12 {
        session.step(&Inputs::default());
        reports += session
            .events()
            .iter()
            .filter_map(linterna::game::progress::Report::from_event)
            .count();
    }
    assert_eq!(reports, 12 + 3);
    let mut again = Session::<Coins>::new(0, 1, 60).unwrap();
    for _ in 0..12 {
        again.step(&Inputs::default());
    }
    assert_eq!(session.hash(), again.hash());
}
