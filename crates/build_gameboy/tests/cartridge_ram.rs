//! The builder, the header and the emulator agree on how much memory a cartridge has: 128 KiB, in 16 banks.

use build_gameboy::emu::GameboyEmulator;
use build_gameboy::header::{CgbMode, HeaderSpec, stamp_cartridge_header};
use build_gameboy::sm83_asm::{Cond, Reg8, Sm83Asm};
use build_gameboy::wasm_aot::{compile_game_wasm_to_gb, compile_test_rom};

const HEADER: HeaderSpec<'static> = HeaderSpec {
    title: "MEMORY",
    cgb: CgbMode::DmgOnly,
    version: 0,
};

/// A game with `memory` as its memory section.
fn game(memory: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(module {memory} (func (export "gb_step") (param i32) (result i32) (i32.const 0)))"#
    ))
    .unwrap()
}

fn run(wat: &str, arg: u32) -> u32 {
    let wasm = wat::parse_str(wat).unwrap();
    let (rom, done, result) = compile_test_rom(&wasm, "run", arg).unwrap();
    let mut emu = GameboyEmulator::from_rom(rom).unwrap();
    emu.run_until_pc(done, 5_000_000).unwrap();
    u32::from_le_bytes([0, 1, 2, 3].map(|i| emu.read_wram(result + i)))
}

#[test]
fn a_game_that_needs_more_memory_than_a_cartridge_has_is_refused() {
    compile_game_wasm_to_gb(&game("(memory 2)"), &HEADER).unwrap();
    for (memory, needs) in [("(memory 3)", "192 KiB"), ("(memory 6 8)", "384 KiB")] {
        let Err(error) = compile_game_wasm_to_gb(&game(memory), &HEADER) else {
            panic!("a game with {memory} was built");
        };
        let error = error.to_string();
        assert!(
            error.contains(needs) && error.contains("128 KiB"),
            "{error}"
        );
    }
}

#[test]
fn memory_grows_to_what_the_cartridge_has_and_no_further() {
    let grow = |memory: &str| {
        format!(
            r#"(module {memory}
              (func (export "run") (param i32) (result i32)
                (i32.add
                  (i32.mul (memory.grow (local.get 0)) (i32.const 16))
                  (memory.size))))"#
        )
    };
    let refused = |pages: u32| (-16i32 as u32).wrapping_add(pages);
    assert_eq!(run(&grow("(memory 1)"), 1), 16 + 2);
    assert_eq!(run(&grow("(memory 1)"), 2), refused(1));
    assert_eq!(run(&grow("(memory 1)"), 255), refused(1));
    assert_eq!(run(&grow("(memory 2)"), 1), refused(2));
    assert_eq!(run(&grow("(memory 1 1)"), 1), refused(1), "its own limit");
}

#[test]
fn the_emulator_has_the_banks_that_the_header_declares() {
    // Writes each bank number from 31 down to 0 into that bank.
    let mut asm = Sm83Asm::new(0);
    asm.pad_to(0x0150);
    asm.ld_a_imm8(0x0A);
    asm.ld_mem16_a(0x0000);
    asm.ld_r_imm8(Reg8::B, 32);
    let next = asm.label();
    asm.bind(next);
    asm.dec_r(Reg8::B);
    asm.ld_r_r(Reg8::A, Reg8::B);
    asm.ld_mem16_a(0x4000);
    asm.ld_mem16_a(0xA000);
    asm.or_a_r(Reg8::A);
    asm.jr_cc(Cond::NZ, next);
    let done = asm.current_addr();
    asm.halt();
    let mut rom = asm.finish().unwrap();
    rom.resize(0x8000, 0);
    stamp_cartridge_header(&mut rom, &HEADER).unwrap();

    let mut emu = GameboyEmulator::from_rom(rom).unwrap();
    emu.run_until_pc(done, 1000).unwrap();
    assert_eq!(emu.sram().len(), 128 * 1024);
    for bank in 0..16 {
        assert_eq!(
            emu.read_sram(bank, 0),
            bank as u8,
            "16 to 31 are 0 to 15 again"
        );
    }
}
