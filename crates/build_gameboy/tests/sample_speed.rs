//! How long Pocket Coin takes on the console. The limits hold what was reached. They are not a goal: a game that runs
//! at full speed has 70,224 cycles for a frame.

use build_gameboy::Gameboy;
use build_gameboy::emu::GameboyEmulator;
use builders::{Builder, GameInfo};
use gameboy::keys;
use std::path::Path;

const CYCLES_PER_SECOND: u64 = 4_194_304;
const MOST_TO_START: u64 = 4 * CYCLES_PER_SECOND;
const MOST_PER_FRAME: u64 = 1_900_000;

#[test]
fn the_sample_stays_as_fast_as_it_is() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let game = GameInfo::load(root, "pocket_coin").unwrap();
    let out = std::env::temp_dir().join(format!("linterna-gb-sample-speed-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let built = Gameboy
        .build(&game, &game.release(false).unwrap(), &out)
        .unwrap();
    let rom = std::fs::read(out.join(&built[0].path)).unwrap();
    std::fs::remove_dir_all(&out).unwrap();

    let mut emu = GameboyEmulator::from_rom(rom).unwrap();
    let start = emu.run_game_frames(1, 16_000).unwrap();
    assert!(start < MOST_TO_START, "{start} cycles to start");
    emu.set_buttons(keys::RIGHT);
    let frames = 20;
    let cycles = emu.run_game_frames(frames, frames * 100).unwrap() / u64::from(frames);
    assert!(cycles < MOST_PER_FRAME, "{cycles} cycles a game frame");
}
