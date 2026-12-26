//! What `cargo xtask social` says is left to make in each console, and the ids it refuses (GS-21).

use devtools::android_social::PlayGames;
use devtools::apple_social::GameCenter;
use devtools::social_setup::Has;
use serde_json::json;

fn has() -> Has {
    serde_json::from_value(json!({
        "social": true,
        "achievements": [
            {"id": "first-coin", "title": "First coin", "about": "Pick up a coin.", "hidden": false,
             "target": null},
            {"id": "hoarder", "title": "Hoarder", "about": "Pick up 1,000 coins.", "hidden": true,
             "target": 1000},
            {"id": "miser", "title": "Miser", "about": "Pick up 50,000 coins.", "hidden": false,
             "target": 50000},
        ],
        "tables": [
            {"id": "coins", "title": "Most coins", "higher": true},
            {"id": "fastest", "title": "Fastest vault", "higher": false},
        ],
    }))
    .unwrap()
}

fn apple(table: serde_json::Value) -> GameCenter {
    let settings = json!({"services": ["social"], "game_center": table});
    GameCenter::of(|key| settings.get(key)).unwrap().unwrap()
}

fn google(table: serde_json::Value) -> PlayGames {
    let settings = json!({"services": ["social"], "play_games": table});
    PlayGames::of(&settings).unwrap().unwrap()
}

fn holds(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part} is missing from:\n{text}");
    }
}

#[test]
fn the_list_for_apple_has_apples_ids_and_the_order_of_each_board() {
    let ids = apple(json!({"achievements": {"hoarder": "coins.hoarder"}}));
    let text = has().apple("dev.example.Coins", &ids);
    holds(
        &text,
        &[
            "dev.example.Coins",
            "achievement first-coin: \"First coin\", \"Pick up a coin.\"",
            "achievement coins.hoarder, hidden:",
            "leaderboard coins: \"Most coins\", integer, submission type Best Score, sort order High to Low",
            "leaderboard fastest: \"Fastest vault\", integer, submission type Best Score, sort order Low to High",
        ],
    );
}

#[test]
fn the_list_for_google_says_which_ids_are_missing() {
    let ids = google(json!({"app_id": "12", "achievements": {"first-coin": "Cg_first"}}));
    let text = has().google("dev.example.coins", Some(&ids));
    holds(
        &text,
        &[
            "dev.example.coins",
            "\"Pick up a coin.\", not incremental: has Cg_first",
            "incremental, 1000 steps, hidden: NOT SENT until play_games.achievements has hoarder",
            "incremental, 10000 steps (of 50000): NOT SENT",
            "Larger is better: NOT SENT until play_games.leaderboards has coins",
            "Smaller is better",
        ],
    );
    assert!(!text.contains("app_id ="), "{text}");
    holds(&has().google("dev.example.coins", None), &["app_id ="]);
}

#[test]
fn an_id_the_game_does_not_have_is_refused_by_name() {
    let none = GameCenter::default();
    let wrong = google(json!({"app_id": "12", "leaderboards": {"coin": "Cg_coin"}}));
    let why = has().check(&none, Some(&wrong)).unwrap_err().to_string();
    holds(
        &why,
        &["play_games.leaderboards", "\"coin\"", "\"fastest\""],
    );
    let wrong = apple(json!({"achievements": {"coins": "x"}}));
    let why = has().check(&wrong, None).unwrap_err().to_string();
    holds(&why, &["game_center.achievements", "\"coins\""]);
    has().check(&none, None).unwrap();
}
