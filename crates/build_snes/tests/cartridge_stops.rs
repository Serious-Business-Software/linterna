//! What goes wrong in a game stops the cartridge where it happened, and says what it was, instead of going on with
//! whatever is in memory.

use build_snes::emulator::SnesEmulator;
use build_snes::kernel::{STEPS, TRAP};
use build_snes::{Region, compile_wasm_to_snes_rom};

/// Where the program's memory starts in work RAM.
const MEMORY: usize = 0x2000;
const BEFORE: usize = 0x800;
const AFTER: usize = 0x804;

fn rom(functions: &str, step: &str) -> Vec<u8> {
    let text = format!(
        "(module
          (type $plain (func))
          (memory (export \"memory\") 1)
          (global $sp (mut i32) (i32.const 2048))
          (global (export \"__heap_base\") i32 (i32.const 8192))
          (table 3 funcref)
          (elem (i32.const 0) $nothing $number)
          (func $nothing)
          (func $number (param i32) (result i32) (local.get 0))
          {functions}
          (func (export \"snes_boot\"))
          (func (export \"snes_ppu_ptr\") (result i32) (i32.const 256))
          (func (export \"snes_step\") (param i32 i32) (result i32)
            (i32.store (i32.const {BEFORE}) (i32.add (i32.load (i32.const {BEFORE})) (i32.const 1)))
            (if (i32.eqz (i32.load (i32.const 1024))) (then {step}))
            (i32.store (i32.const {AFTER}) (i32.const 1))
            (i32.const 1)))"
    );
    let wasm = wat::parse_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    compile_wasm_to_snes_rom(&wasm, "STOPS", Region::NorthAmerica, 0).unwrap()
}

fn word(emu: &SnesEmulator, at: usize) -> u16 {
    u16::from_le_bytes([emu.wram()[at], emu.wram()[at + 1]])
}

/// Runs a game whose step does `step`, and returns the number of the trap that stopped it.
fn stops_with(functions: &str, step: &str) -> u16 {
    let mut emu = SnesEmulator::new(rom(functions, step));
    emu.boot().unwrap();
    let stopped = (0..4).any(|_| emu.step_frame(0, 0).is_err());
    assert!(stopped, "went on after {step}");
    assert!(emu.step_cpu().is_err(), "the CPU does nothing any more");
    assert_eq!(
        word(&emu, MEMORY + BEFORE),
        1,
        "the first step began, and no other"
    );
    assert_eq!(word(&emu, MEMORY + AFTER), 0, "nothing ran after {step}");
    assert_eq!(word(&emu, (STEPS & 0xFFFF) as usize), 0, "no step was done");
    word(&emu, (TRAP & 0xFFFF) as usize)
}

#[test]
fn a_panic_stops_the_game() {
    assert_eq!(stops_with("", "unreachable"), 1);
}

#[test]
fn a_division_by_zero_stops_the_game() {
    for (ty, op) in [
        ("i32", "div_u"),
        ("i32", "div_s"),
        ("i32", "rem_u"),
        ("i32", "rem_s"),
        ("i64", "div_u"),
        ("i64", "div_s"),
        ("i64", "rem_u"),
        ("i64", "rem_s"),
    ] {
        // The divisor comes from memory, so that the compiler does not know it.
        let step = format!("(drop ({ty}.{op} ({ty}.const 9) ({ty}.load (i32.const 1024))))");
        let used = format!("({ty}.store (i32.const 2048) {})", &step[6..step.len() - 1]);
        assert_eq!(stops_with("", &used), 3, "{ty}.{op}");
    }
}

#[test]
fn the_one_quotient_that_does_not_fit_stops_the_game() {
    for (ty, least) in [("i32", "0x80000000"), ("i64", "0x8000000000000000")] {
        let step = format!(
            "({ty}.store (i32.const 2048)
              ({ty}.div_s ({ty}.const {least}) ({ty}.sub ({ty}.load (i32.const 1024)) ({ty}.const 1))))"
        );
        assert!(stops_with("", &step) > 0, "{ty}");
    }
}

#[test]
fn arithmetic_with_floats_stops_the_game_instead_of_giving_zero() {
    let step = "(i32.store (i32.const 2048)
        (i32.trunc_f32_s (f32.mul (f32.convert_i32_s (i32.load (i32.const 1024))) (f32.const 2))))";
    assert_eq!(stops_with("", step), 2);
}

#[test]
fn floats_in_code_that_does_not_run_cost_nothing() {
    let functions = "(func $never (result i32) (i32.trunc_f64_s (f64.sqrt (f64.const 2))))";
    let step = "(if (i32.load (i32.const 1024)) (then (i32.store (i32.const 2048) (call $never))))";
    let mut emu = SnesEmulator::new(rom(functions, step));
    emu.boot().unwrap();
    for _ in 0..3 {
        emu.step_frame(0, 0).unwrap();
    }
    assert_eq!(word(&emu, MEMORY + AFTER), 1);
}

#[test]
fn a_bad_call_through_the_table_stops_the_game() {
    for entry in [1, 2, 3, 70_000] {
        let step = format!("(call_indirect (type $plain) (i32.const {entry}))");
        assert_eq!(stops_with("", &step), 5, "entry {entry}");
    }
}

#[test]
fn a_game_that_calls_itself_too_often_stops_before_it_overwrites_anything() {
    // On the stack of the CPU, which has the variables of each call.
    let deep = "(func $deep (param i32) (result i32)
        (if (result i32) (i32.eqz (local.get 0))
          (then (i32.const 0))
          (else (i32.add (local.get 0) (call $deep (i32.sub (local.get 0) (i32.const 1)))))))";
    let call = |n: u32| format!("(i32.store (i32.const 2048) (call $deep (i32.const {n})))");
    assert_eq!(stops_with(deep, &call(60_000)), 4);
    // On the stack of the program, which has its arrays.
    let wide = "(func $wide (param i32) (result i32) (local i32)
        (global.set $sp (local.tee 1 (i32.sub (global.get $sp) (i32.const 512))))
        (i32.store (local.get 1) (local.get 0))
        (if (local.get 0) (then (drop (call $wide (i32.sub (local.get 0) (i32.const 1))))))
        (global.set $sp (i32.add (local.get 1) (i32.const 512)))
        (i32.load (local.get 1)))";
    let step = "(i32.store (i32.const 2048) (call $wide (i32.const 100)))";
    assert_eq!(stops_with(wide, step), 4);

    let mut emu = SnesEmulator::new(rom(deep, &call(20)));
    emu.boot().unwrap();
    emu.step_frame(0, 0).unwrap();
    emu.step_frame(0, 0).unwrap();
    assert_eq!(word(&emu, MEMORY + 2048), 210, "20 calls are no problem");
}
