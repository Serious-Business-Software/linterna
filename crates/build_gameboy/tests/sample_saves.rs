//! Pocket Coin saves with START and loads with SELECT, in a cartridge that is switched off in between.

use build_gameboy::Gameboy;
use build_gameboy::emu::GameboyEmulator;
use build_gameboy::wasm_aot::SAVE_BANK;
use builders::{Builder, GameInfo};
use gameboy::keys;
use std::path::Path;

/// The most LCD frames that the sample may take for a game frame, also one that saves or loads.
const LIMIT: u32 = 1000;

fn player_x(emu: &GameboyEmulator) -> u8 {
    // The coin and the hazard are the first two sprites.
    emu.snapshot_ppu().oam[2].x
}

fn play(emu: &mut GameboyEmulator, buttons: u8, frames: u32) {
    emu.set_buttons(buttons);
    emu.run_game_frames(frames, frames * LIMIT).unwrap();
}

#[test]
fn the_sample_keeps_its_save_while_the_console_is_off() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let game = GameInfo::load(root, "pocket_coin").unwrap();
    let out = std::env::temp_dir().join(format!("linterna-gb-sample-saves-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let built = Gameboy
        .build(&game, &game.release(false).unwrap(), &out)
        .unwrap();
    let rom = std::fs::read(out.join(&built[0].path)).unwrap();
    std::fs::remove_dir_all(&out).unwrap();

    let mut emu = GameboyEmulator::from_rom(rom).unwrap();
    emu.run_game_frames(1, 16_000).unwrap();
    let start = player_x(&emu);
    play(&mut emu, keys::LEFT, 4);
    let bank = |emu: &GameboyEmulator| (0..0x2000).any(|at| emu.read_sram(SAVE_BANK, at) != 0);
    assert!(
        !bank(&emu),
        "the game's own memory reached into the save bank"
    );
    play(&mut emu, keys::START, 2);
    assert!(bank(&emu), "nothing was saved");
    let saved = player_x(&emu);
    assert!(saved < start, "{saved} {start}");

    emu.power_cycle().unwrap();
    emu.run_game_frames(1, 16_000).unwrap();
    assert_eq!(player_x(&emu), start, "a new game");
    play(&mut emu, keys::SELECT, 2);
    assert_eq!(player_x(&emu), saved);
}
