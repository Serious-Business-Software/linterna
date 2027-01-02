//! What a cartridge holds in its memory: a game and its data have to fit in the 128 KiB that a cartridge can have.

use build_gameboy::Settings;
use build_gameboy::shim::build_game_wasm;
use builders::GameInfo;
use std::path::Path;
use wasmparser::{Parser, Payload};

/// The bytes of data that `wasm` copies into memory when it starts.
fn data_bytes(wasm: &[u8]) -> usize {
    let mut bytes = 0;
    for payload in Parser::new(0).parse_all(wasm) {
        if let Payload::DataSection(segments) = payload.unwrap() {
            bytes += segments
                .into_iter()
                .map(|s| s.unwrap().data.len())
                .sum::<usize>();
        }
    }
    bytes
}

#[test]
fn a_game_that_draws_text_does_not_carry_the_desktop_font() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let game = GameInfo::load(root, "pocket_coin").unwrap();
    let wasm = build_game_wasm(&game, &Settings::of(&game).unwrap()).unwrap();
    let data = data_bytes(&wasm);
    assert!(data < 16 * 1024, "{data} bytes of data");
}
