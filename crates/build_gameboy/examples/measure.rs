//! Measures an exported cartridge in the test emulator: how long it takes to start, how many cycles a game frame
//! takes, how much memory the game has, and what it writes to the screen's memory and when.
//!
//! `cargo run --release -p build_gameboy --example measure -- pocket_coin`

use build_gameboy::Gameboy;
use build_gameboy::emu::{GameboyEmulator, T_CYCLES_PER_FRAME};
use build_gameboy::sm83_runtime::WRAM_MEM_PAGES;
use builders::{Builder, GameInfo};
use gameboy::keys;
use std::path::Path;

const CYCLES_PER_SECOND: f64 = 4_194_304.0;
const FRAMES: u32 = 30;

fn main() -> anyhow::Result<()> {
    let package = std::env::args().nth(1).unwrap_or("pocket_coin".into());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let game = GameInfo::load(&root.canonicalize()?, &package)?;
    let out = std::env::temp_dir().join(format!("linterna-gb-measure-{}", std::process::id()));
    std::fs::create_dir_all(&out)?;
    let built = Gameboy.build(&game, &game.release(false)?, &out)?;
    let rom = std::fs::read(out.join(&built[0].path))?;
    std::fs::remove_dir_all(&out)?;

    println!("cartridge: {} KiB", rom.len() / 1024);
    let mut emu = GameboyEmulator::from_rom(rom)?;
    let boot = emu.run_game_frames(1, 60 * 600)?;
    println!("start: {:.2} s", boot as f64 / CYCLES_PER_SECOND);
    for (what, buttons) in [("still", 0), ("moving", keys::RIGHT | keys::A)] {
        emu.set_buttons(buttons);
        let (lost, outside) = (emu.lost_video_writes(), emu.vram_writes_outside_vblank());
        let cycles = emu.run_game_frames(FRAMES, FRAMES * 600)? / u64::from(FRAMES);
        println!(
            "{what}: {cycles} cycles a game frame, {:.1} LCD frames, {:.2} a second",
            cycles as f64 / f64::from(T_CYCLES_PER_FRAME),
            CYCLES_PER_SECOND / cycles as f64,
        );
        println!(
            "{what}: in {FRAMES} frames, {} writes to video memory outside VBlank, {} of them lost",
            emu.vram_writes_outside_vblank() - outside,
            emu.lost_video_writes() - lost,
        );
    }
    let pages = emu.read_wram(usize::from(WRAM_MEM_PAGES - 0xC000));
    println!("memory: {} KiB", u32::from(pages) * 64);
    Ok(())
}
