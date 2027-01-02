//! A cartridge changes what the screen shows without losing any of it, and writes only what changed.

use build_gameboy::emu::GameboyEmulator;
use build_gameboy::header::{CgbMode, HeaderSpec};
use build_gameboy::wasm_aot::compile_game_wasm_to_gb;
use gameboy::ppu::{ABI_MAGIC, ABI_OFFSET_BG_MAP, ABI_OFFSET_OAM, ABI_OFFSET_TILES};

/// Where the picture is in the game's memory: its map goes over the edge of an 8 KiB bank of cartridge RAM.
const PICTURE: usize = 0x1F00;

/// A game that runs `step` with the buttons in local 0 and then returns a picture with `tiles` tiles.
fn game(tiles: u8, step: &str) -> GameboyEmulator {
    let mut head = ABI_MAGIC.to_vec();
    head.extend([0x93, 0xE4, 0xE0, 0xD4, 0, 0, 7, 144, tiles, 0, 1, 1]);
    let head: String = head.iter().map(|byte| format!("\\{byte:02x}")).collect();
    let wasm = wat::parse_str(format!(
        r#"(module (memory 1 1)
          (data (i32.const {PICTURE}) "{head}")
          (func (export "gb_step") (param i32) (result i32) (local $i i32)
            (if (local.get 0) (then {step}
              (i32.store8 offset=14 (i32.const {PICTURE})
                (i32.add (i32.load8_u offset=14 (i32.const {PICTURE})) (i32.const 1)))))
            (i32.const {PICTURE})))"#
    ))
    .unwrap();
    let header = HeaderSpec {
        title: "SCREEN",
        cgb: CgbMode::DmgOnly,
        version: 0,
    };
    GameboyEmulator::from_rom(compile_game_wasm_to_gb(&wasm, &header).unwrap()).unwrap()
}

/// Writes the value of `value`, in which local 1 counts, into `len` bytes of the picture from `at`.
fn fill(at: usize, len: usize, value: &str) -> String {
    format!(
        r#"(local.set $i (i32.const 0))
        (loop $next
          (i32.store8 offset={} (local.get $i) {value})
          (br_if $next (i32.lt_u
            (local.tee $i (i32.add (local.get $i) (i32.const 1)))
            (i32.const {len}))))"#,
        PICTURE + at
    )
}

#[test]
fn a_picture_that_changes_everywhere_arrives_whole() {
    let map = fill(
        ABI_OFFSET_BG_MAP,
        1024,
        "(i32.add (local.get $i) (local.get 0))",
    );
    let oam = fill(
        ABI_OFFSET_OAM,
        160,
        "(i32.add (local.get $i) (local.get 0))",
    );
    let mut emu = game(1, &(map + &oam));
    emu.run_game_frames(1, 1000).unwrap();
    for buttons in [1u8, 2, 4] {
        emu.set_buttons(buttons);
        emu.run_game_frames(2, 2000).unwrap();
        for row in 0..18 {
            for col in 0..20 {
                let cell = row * 32 + col;
                let expected = (cell as u8).wrapping_add(buttons);
                assert_eq!(emu.vram_byte(0x1800 + cell), expected, "{col},{row}");
            }
        }
        assert_eq!(emu.oam_byte(159), 159 + buttons);
    }
    assert_eq!(emu.lost_video_writes(), 0);
    assert_eq!(emu.vram_writes_outside_vblank(), 0);
}

#[test]
fn a_picture_that_stays_the_same_is_not_written_again() {
    let one_cell = format!(
        "(i32.store8 offset={} (i32.const 0) (local.get 0))",
        PICTURE + ABI_OFFSET_BG_MAP + 17 * 32 + 19
    );
    let mut emu = game(8, &one_cell);
    emu.run_game_frames(1, 1000).unwrap();
    emu.set_buttons(1);
    emu.run_game_frames(2, 100).unwrap();
    let before = emu.vram_writes();
    emu.run_game_frames(3, 100).unwrap();
    assert_eq!(emu.vram_writes(), before, "nothing changed");
    emu.set_buttons(2);
    emu.run_game_frames(2, 100).unwrap();
    assert_eq!(emu.vram_writes(), before + 1, "one cell changed");
    assert_eq!(emu.vram_byte(0x1800 + 17 * 32 + 19), 2);
}

#[test]
fn new_tiles_arrive_whole_while_the_screen_is_on() {
    let tiles = fill(
        ABI_OFFSET_TILES,
        256 * 16,
        "(i32.add (i32.shr_u (local.get $i) (i32.const 4)) (local.get $i))",
    );
    let count = format!(
        "(i32.store16 offset={} (i32.const 0) (i32.const 256))",
        PICTURE + 12
    );
    let mut emu = game(100, &(tiles + &count));
    emu.run_game_frames(1, 1000).unwrap();
    emu.set_buttons(1);
    emu.run_game_frames(2, 4000).unwrap();
    for at in 100 * 16..256 * 16 {
        assert_eq!(emu.vram_byte(at), ((at >> 4) + at) as u8, "byte {at}");
    }
    assert_eq!(emu.vram_byte(99 * 16 + 1), 0, "an old tile was sent again");
    assert_eq!(emu.lost_video_writes(), 0);
}
