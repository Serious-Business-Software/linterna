//! A game that cannot run on the device is told so before anything is built, with the crates that stand in its way.

mod support;

use build_playdate::{Playdate, Tools};
use builders::{Builder, GameInfo};
use std::fs;
use support::{game, put};

/// What the builder has against `game`, on a machine that has everything else. A release that starts without a
/// `Cargo.lock` has to hear the same from `prepare`.
fn against(game: &GameInfo) -> Vec<String> {
    let builder = Playdate::with_tools(Tools {
        host_os: "macos",
        project: None,
        kit: None,
        toolchain: |_| Vec::new(),
    });
    let release = game.release(true).unwrap();
    let needs = builder.needs(game, &release);
    let machine = |what: &str| what.starts_with("The p") || what.starts_with("The P");
    let found: Vec<String> = needs
        .iter()
        .filter(|need| !machine(&need.what))
        .map(|need| format!("{}. {}", need.what, need.fix))
        .collect();
    let prepared = builder.prepare(game, &release).err();
    let prepared: Vec<String> = prepared.iter().map(|why| why.to_string()).collect();
    assert_eq!(found, prepared);
    found
}

fn write(game: &GameInfo, file: &str, text: &str) {
    put(&game.root, file, text);
}

#[test]
fn a_one_bit_game_without_std_fits() {
    assert_eq!(against(&game("")), [""; 0]);
}

#[test]
fn a_game_in_colour_does_not() {
    let game = game("");
    let text = "#![no_std]\n// const ONE_BIT: not yet.\n";
    write(&game, "crates/coin_rush/src/lib.rs", text);
    let found = against(&game);
    assert_eq!(found.len(), 1);
    let what = "coin_rush is not a one-bit game, and the device shows only black and white. ";
    assert!(
        found[0].starts_with(what) && found[0].contains("`Game::ONE_BIT`"),
        "{found:?}"
    );
    // It may be in any file of the game.
    let rules = "impl Game for CoinRush {\n    const ONE_BIT: Option<OneBit> = None;\n}\n";
    write(&game, "crates/coin_rush/src/play/rules.rs", rules);
    assert_eq!(against(&game), [""; 0]);
}

#[test]
fn a_game_that_does_not_run_on_handheld_does_not() {
    let game = game("");
    let file = game.dir.join("Cargo.toml");
    let text = fs::read_to_string(&file).unwrap();
    let text = text
        .replace("handheld = ", "linterna = ")
        .replace("../handheld", "../linterna");
    fs::write(&file, text).unwrap();
    let lock = game.root.join("Cargo.lock");
    let text = fs::read_to_string(&lock).unwrap();
    fs::write(&lock, text.replace(" \"handheld\",", " \"linterna\",")).unwrap();
    let found = against(&game);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("coin_rush does not run on `handheld`"),
        "{found:?}"
    );
}

#[test]
fn what_needs_the_standard_library_is_named() {
    let game = game("");
    // A comment does not make it so.
    write(&game, "crates/handheld/src/lib.rs", "//! #![no_std]\n");
    let found = against(&game);
    assert_eq!(found.len(), 1);
    let what =
        "coin_rush needs the standard library, which the device does not have, for: handheld. ";
    assert!(found[0].starts_with(what), "{found:?}");
    let own = "const ONE_BIT: Option<u8> = Some(1);\n";
    write(&game, "crates/coin_rush/src/lib.rs", own);
    let found = against(&game);
    assert!(found[0].contains("for: coin_rush, handheld. "), "{found:?}");
}

/// Default features are off in the release, so only those that the game's settings turn on count.
#[test]
fn a_feature_that_brings_std_counts_only_when_it_is_on() {
    let features = "[features]\ndefault = [\"std\"]\nstd = []\nwide = [\"std\"]\n";
    for (setting, fits) in [("", true), ("playdate_features = [\"wide\"]\n", false)] {
        let game = game(&format!("{setting}{features}"));
        let text = "#![cfg_attr(not(feature = \"std\"), no_std)]\nconst ONE_BIT: u8 = 1;\n";
        write(&game, "crates/coin_rush/src/lib.rs", text);
        assert_eq!(against(&game).is_empty(), fits, "{setting}");
    }
}

#[test]
fn a_feature_that_is_not_there_is_said() {
    let game = game("playdate_features = [\"deep\"]\n");
    let release = game.release(true).unwrap();
    let found = Playdate::default().needs(&game, &release);
    let last = &found.last().unwrap().what;
    let what = "cargo cannot say what coin_rush is built from: ";
    assert!(last.starts_with(what) && last.contains("deep"), "{last}");
}
