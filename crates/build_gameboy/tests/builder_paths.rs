//! A cartridge is given to other people, so it must not say where on a computer it was built.

use build_gameboy::Settings;
use build_gameboy::shim::build_game_wasm;
use builders::GameInfo;
use std::path::Path;

fn holds(wasm: &[u8], text: &str) -> bool {
    wasm.windows(text.len()).any(|w| w == text.as_bytes())
}

#[test]
fn a_cartridge_does_not_name_the_folders_of_its_builder() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let game = GameInfo::load(root, "pocket_coin").unwrap();
    let wasm = build_game_wasm(&game, &Settings::of(&game).unwrap()).unwrap();
    assert!(
        !holds(&wasm, root.to_str().unwrap()),
        "the project's folder"
    );
    let home = std::env::var("HOME").unwrap();
    assert!(home.len() > 1 && !holds(&wasm, &home), "the home folder");
}
