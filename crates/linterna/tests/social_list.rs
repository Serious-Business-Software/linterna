//! A game's achievements and score tables as JSON, which is how `cargo xtask social` reads them from the game's own
//! binary (GS-20).

use linterna::game::progress::{Achievement, ScoreTable};
use linterna::prelude::*;
use linterna::social::social_json;

static EARNED: [Achievement; 2] = [
    Achievement::new("first-coin", "First coin", "Pick up a coin."),
    Achievement::new("hoarder", "Hoarder", "Pick up 1,000 coins.")
        .target(1000)
        .hidden(),
];
static TABLES: [ScoreTable; 2] = [
    ScoreTable::new("coins", "Most coins", 10),
    ScoreTable::new("fastest", "Fastest vault", 5).lower_is_better(),
];
static TWICE: [ScoreTable; 2] = [
    ScoreTable::new("coins", "Most coins", 10),
    ScoreTable::new("coins", "Coins", 5),
];

struct Coins<const WRONG: bool>;

impl<const WRONG: bool> Game for Coins<WRONG> {
    type Config = ();
    type State = u8;
    const NAME: &'static str = "coins";
    const TICK_RATE: u32 = 60;
    const SOCIAL: bool = true;
    fn init(_: &(), _: u32) -> Result<u8, ConfigError> {
        Ok(0)
    }
    fn tick(_: &mut u8, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &u8, h: &mut StateHasher) {
        h.write_u32(u32::from(*state));
    }
    fn draw(_: &u8, _: &mut DrawList) {}
    fn view(_: &u8) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
    fn achievements() -> &'static [Achievement] {
        &EARNED
    }
    fn score_tables() -> &'static [ScoreTable] {
        if WRONG { &TWICE } else { &TABLES }
    }
}

#[test]
fn the_list_says_what_each_console_needs() {
    let json = social_json::<Coins<false>>().unwrap();
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "social": true,
            "achievements": [
                {"id": "first-coin", "title": "First coin", "about": "Pick up a coin.", "hidden": false,
                 "target": null},
                {"id": "hoarder", "title": "Hoarder", "about": "Pick up 1,000 coins.", "hidden": true,
                 "target": 1000},
            ],
            "tables": [
                {"id": "coins", "title": "Most coins", "higher": true},
                {"id": "fastest", "title": "Fastest vault", "higher": false},
            ],
        })
    );
}

#[test]
fn an_id_that_is_there_twice_is_refused_by_name() {
    let why = social_json::<Coins<true>>().unwrap_err().to_string();
    assert!(why.contains("score table \"coins\""), "{why}");
}
