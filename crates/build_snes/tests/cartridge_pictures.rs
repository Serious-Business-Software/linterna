//! What a game shows gets to the PPU while it does not draw, however much that is, and the game waits until all of it
//! is there.

use build_snes::emulator::SnesEmulator;
use build_snes::{Region, compile_wasm_to_snes_rom};

/// A game whose picture is `tiles` bytes for VRAM and all colours, both full of the number of the step.
fn game(tiles: u32) -> SnesEmulator {
    let text = format!(
        "(module
          (memory (export \"memory\") 1)
          (func $show (param $n i32)
            (memory.fill (i32.const 0x1000) (local.get $n) (i32.const {tiles}))
            (memory.fill (i32.const 0x800) (local.get $n) (i32.const 512))
            (i32.store16 (i32.const 256) (i32.const 2))
            (i32.store (i32.const 288) (i32.const 0x1000))
            (i32.store16 (i32.const 292) (i32.const 0x2000))
            (i32.store16 (i32.const 294) (i32.const {tiles}))
            (i32.store (i32.const 296) (i32.const 0x800))
            (i32.store16 (i32.const 300) (i32.const 0x8000))
            (i32.store16 (i32.const 302) (i32.const 512)))
          (func (export \"snes_boot\") (call $show (i32.const 1)))
          (func (export \"snes_ppu_ptr\") (result i32) (i32.const 256))
          (func (export \"snes_step\") (param i32 i32) (result i32)
            (i32.store (i32.const 0) (i32.add (i32.load (i32.const 0)) (i32.const 1)))
            (call $show (i32.add (i32.load (i32.const 0)) (i32.const 1)))
            (i32.const 1)))"
    );
    let wasm = wat::parse_str(&text).unwrap();
    let rom = compile_wasm_to_snes_rom(&wasm, "VIDEO", Region::NorthAmerica, 0).unwrap();
    let mut emu = SnesEmulator::power_on(rom, 0x33, None);
    emu.boot().unwrap();
    emu
}

/// Runs until the colours of the next picture are there, and returns how many refreshes that took. They are the last
/// that is sent.
fn next_picture(emu: &mut SnesEmulator) -> u64 {
    let before = emu.ppu().cgram_word(7);
    let mut refreshes = 0;
    while emu.ppu().cgram_word(7) == before {
        refreshes += emu.step_frame(0, 0).unwrap().refreshes;
        assert!(refreshes < 20, "no new picture");
    }
    refreshes
}

#[test]
fn a_picture_of_any_size_arrives_whole_and_never_late() {
    // The largest needs three refreshes to be made and three to be sent.
    for (tiles, most) in [(64, 1), (4_096, 2), (16_384, 6)] {
        let mut emu = game(tiles);
        // The first is sent with the screen off.
        next_picture(&mut emu);
        next_picture(&mut emu);
        for picture in 3..9 {
            let refreshes = next_picture(&mut emu);
            assert!(refreshes <= most, "{tiles} bytes took {refreshes}");
            assert_eq!(emu.ppu().cgram_word(7), picture * 0x101, "none is left out");
            for word in [0, 1, tiles as usize / 4, tiles as usize / 2 - 1] {
                let tile = emu.ppu().vram_word(0x2000 + word);
                assert_eq!(tile, picture * 0x101, "word {word} of {tiles} bytes");
            }
        }
        let transfers = emu.take_transfers();
        assert_eq!(transfers.dropped, 0);
        assert!(
            transfers.sent >= 6 * u64::from(tiles + 512),
            "{transfers:?}"
        );
    }
}
