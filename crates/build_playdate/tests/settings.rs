//! What a game says about its Playdate release: what is taken when it says nothing, and what is refused.

mod support;

use build_playdate::Settings;
use support::game;

#[test]
fn a_game_that_says_nothing_has_a_name_an_id_and_a_runner() {
    let settings = Settings::of(&game("")).unwrap();
    assert_eq!(settings.runner, "coin_rush::runner");
    assert_eq!(settings.features, [""; 0]);
    assert_eq!(settings.name, "Coin Rush");
    assert_eq!(settings.author, "Linterna");
    assert_eq!(settings.description, "Coin Rush");
    assert_eq!(settings.id, "dev.seriousbusiness.coin_rush");
}

#[test]
fn a_game_can_say_all_of_it() {
    let said = "playdate_name = \"Coin Rush!\"\nplaydate_author = \"Me\"\nplaydate_description = \" Coins. \"\n\
                playdate_bundle_id = \"com.example.coins-2\"\nplaydate_runner = \"coin_rush::small::start\"\n\
                playdate_features = [\"small\", \"dep_1/x\"]\n";
    let refused = Settings::of(&game(said)).unwrap_err().to_string();
    assert!(refused.contains("a list of feature names"), "{refused}");
    let settings = Settings::of(&game(&said.replace("/x", ""))).unwrap();
    assert_eq!(settings.runner, "coin_rush::small::start");
    assert_eq!(settings.features, ["small", "dep_1"]);
    assert_eq!(settings.name, "Coin Rush!");
    assert_eq!(settings.author, "Me");
    assert_eq!(settings.description, "Coins.");
    assert_eq!(settings.id, "com.example.coins-2");
}

#[test]
fn what_cannot_be_used_is_refused() {
    for (setting, why) in [
        ("playdate_runner = \"a game\"", "playdate_runner must be"),
        ("playdate_name = 3", "playdate_name must be one line"),
        ("playdate_name = \" \"", "playdate_name must be one line"),
        (
            "playdate_name = \"Panic Room\"",
            "the kit's licence does not allow",
        ),
        (
            "playdate_author = \"A\\nversion=9\"",
            "playdate_author must be one line",
        ),
        (
            "playdate_bundle_id = \"game\"",
            "playdate_bundle_id must be",
        ),
        (
            "playdate_bundle_id = \"a..b\"",
            "playdate_bundle_id must be",
        ),
        (
            "playdate_features = \"all\"",
            "playdate_features must be a list",
        ),
    ] {
        let refused = Settings::of(&game(setting)).unwrap_err().to_string();
        assert!(refused.contains(why), "{setting}: {refused}");
    }
}
