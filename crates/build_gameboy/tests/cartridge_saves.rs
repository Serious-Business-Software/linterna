//! A cartridge keeps its saves while the console is off: boot clears the game's memory but not the save bank.

use build_gameboy::emu::GameboyEmulator;
use build_gameboy::header::{CgbMode, HeaderSpec};
use build_gameboy::wasm_aot::{SAVE_BANK, compile_game_wasm_to_gb};
use gameboy::saves::SAVE_BYTES;

/// Where the game keeps its copy of the save bank: over the edges of two RAM banks.
const COPY: usize = 0x1F80;

const HEADER: HeaderSpec<'static> = HeaderSpec {
    title: "SAVES",
    cgb: CgbMode::DmgOnly,
    version: 0,
};

/// A game that adds the buttons to the first and the last byte of a half of the saves, 1 or 2, while it holds any.
fn game(half: usize, heap_base: usize) -> anyhow::Result<Vec<u8>> {
    let first = COPY + (half - 1) * SAVE_BYTES / 2;
    let last = first + SAVE_BYTES / 2 - 1;
    let add = |at: usize| {
        format!(
            "(i32.store8 (i32.const {at}) (i32.add (i32.load8_u (i32.const {at})) (local.get 0)))"
        )
    };
    let wasm = wat::parse_str(format!(
        r#"(module (memory 1) (global $changed (mut i32) (i32.const 0))
          (global (export "__heap_base") i32 (i32.const {heap_base}))
          (func (export "gb_saves") (result i32) (i32.const {COPY}))
          (func (export "gb_saves_changed") (result i32)
            (global.get $changed) (global.set $changed (i32.const 0)))
          (func (export "gb_step") (param i32) (result i32)
            (if (local.get 0) (then {} {} (global.set $changed (i32.const {half}))))
            (i32.const 0)))"#,
        add(first),
        add(last),
    ))
    .unwrap();
    compile_game_wasm_to_gb(&wasm, &HEADER)
}

/// The two bytes that [`game`] changes, in the save bank.
fn saved(emu: &GameboyEmulator, half: usize) -> [u8; 2] {
    let first = (half - 1) * SAVE_BYTES / 2;
    [first, first + SAVE_BYTES / 2 - 1].map(|at| emu.read_sram(SAVE_BANK, at))
}

#[test]
fn saves_are_there_when_the_console_is_switched_on_again() {
    for half in [1, 2] {
        let mut emu = GameboyEmulator::from_rom(game(half, 0x4000).unwrap()).unwrap();
        emu.run_game_frames(1, 1000).unwrap();
        emu.set_buttons(5);
        emu.run_game_frames(1, 100).unwrap();
        emu.set_buttons(0);
        emu.run_game_frames(1, 100).unwrap();
        assert_eq!(saved(&emu, half), [5, 5]);

        // The game adds to what it saved, so it has to get it back first.
        emu.power_cycle().unwrap();
        emu.run_game_frames(1, 1000).unwrap();
        assert_eq!(saved(&emu, half), [5, 5]);
        emu.set_buttons(2);
        emu.run_game_frames(1, 100).unwrap();
        emu.set_buttons(0);
        emu.run_game_frames(1, 100).unwrap();
        assert_eq!(saved(&emu, half), [7, 7]);
        assert_eq!(
            saved(&emu, 3 - half),
            [0, 0],
            "the other half did not change"
        );
    }
}

#[test]
fn a_game_without_room_for_the_save_bank_is_refused() {
    game(1, 56 * 1024).unwrap();
    let Err(error) = game(1, 56 * 1024 + 1) else {
        panic!("its memory would run into the saves");
    };
    assert!(error.to_string().contains("56 KiB"), "{error}");
}

#[test]
fn memory_starts_as_zeros_whatever_was_left_in_it() {
    let wasm = wat::parse_str(
        r#"(module (memory 2 2) (func (export "gb_step") (param i32) (result i32)
          (i32.store8 (i32.const 0x1FFFF) (i32.add (i32.load8_u (i32.const 0x1FFFF)) (i32.const 1)))
          (i32.const 0)))"#,
    )
    .unwrap();
    let rom = compile_game_wasm_to_gb(&wasm, &HEADER).unwrap();
    let mut emu = GameboyEmulator::from_rom(rom).unwrap();
    for _ in 0..2 {
        emu.run_game_frames(1, 2000).unwrap();
        assert_eq!(emu.read_sram(15, 0x1FFF), 1);
        emu.power_cycle().unwrap();
    }
}
