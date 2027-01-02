//! A cartridge works whatever is in the memory of the console when it is switched on, keeps its saves, and is not built
//! when it needs more memory than there is.

use build_snes::emulator::SnesEmulator;
use build_snes::{Region, aot, compile_wasm_to_snes_rom};

const MEMORY: usize = 0x2000;

fn compile(text: &str) -> anyhow::Result<Vec<u8>> {
    let wasm = wat::parse_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    compile_wasm_to_snes_rom(&wasm, "MEMORY", Region::NorthAmerica, 0)
}

fn number(emu: &SnesEmulator, at: usize) -> u32 {
    let at = MEMORY + at;
    u32::from_le_bytes(emu.wram()[at..at + 4].try_into().unwrap())
}

#[test]
fn all_memory_is_zero_at_first_but_for_the_data() {
    // The first step adds up everything up to the block, and what comes after it.
    let text = r#"(module
      (memory (export "memory") 1)
      (data (i32.const 4096) "\07\00\00\00")
      (func $sum (param $at i32) (param $end i32) (result i32) (local $sum i32)
        (loop $more
          (local.set $sum (i32.add (local.get $sum) (i32.load (local.get $at))))
          (local.set $at (i32.add (local.get $at) (i32.const 4)))
          (br_if $more (i32.lt_u (local.get $at) (local.get $end))))
        (local.get $sum))
      (func (export "snes_boot") (local $unset i32)
        (i32.store (i32.const 0xC000) (i32.add (local.get $unset)
          (i32.add (call $sum (i32.const 0) (i32.const 0xC000)) (call $sum (i32.const 0xC004) (i32.const 0x10000))))))
      (func (export "snes_ppu_ptr") (result i32) (i32.const 256))
      (func (export "snes_step") (param i32 i32) (result i32) (i32.const 0)))"#;
    let rom = compile(text).unwrap();
    for fill in [0x00, 0xFF, 0x55, 0xA9] {
        let mut emu = SnesEmulator::power_on(rom.clone(), fill, None);
        emu.boot().unwrap();
        assert_eq!(
            number(&emu, 0xC000),
            7,
            "memory was {fill:#04x} at power-on"
        );
        emu.step_frame(0, 0).unwrap();
        emu.step_frame(0, 0).unwrap();
    }
}

/// A game that counts its starts in its saves at 0x2000, and asks for them to be kept.
const SAVES: &str = r#"(module
  (memory (export "memory") 1)
  (func (export "snes_boot"))
  (func (export "snes_save_ptr") (result i32) (i32.const 0x2000))
  (func (export "snes_ppu_ptr") (result i32) (i32.const 256))
  (func (export "snes_step") (param i32 i32) (result i32)
    (i32.store16 (i32.const 284) (i32.const 0))
    (if (i32.eqz (i32.load (i32.const 0x1000))) (then
      (i32.store (i32.const 0x1000) (i32.const 1))
      (if (i32.ne (i32.load (i32.const 0x2000)) (i32.const 0x12345678)) (then
        (memory.fill (i32.const 0x2000) (i32.const 0) (i32.const 0x1000))
        (i32.store (i32.const 0x2000) (i32.const 0x12345678))))
      (i32.store (i32.const 0x2FFC) (i32.add (i32.load (i32.const 0x2FFC)) (i32.const 1)))
      (i32.store16 (i32.const 284) (i32.const 1))))
    (i32.const 0)))"#;

#[test]
fn saves_outlive_the_power_and_the_start_of_the_next_game() {
    let rom = compile(SAVES).unwrap();
    let mut battery: Option<Vec<u8>> = None;
    for start in 1..=3 {
        // The console has something else in its own memory each time, and the battery keeps the cartridge's. The first
        // time that has never been written.
        let mut emu = SnesEmulator::power_on(rom.clone(), 0x50 + start as u8, battery.as_deref());
        emu.boot().unwrap();
        for _ in 0..3 {
            emu.step_frame(0, 0).unwrap();
        }
        assert_eq!(number(&emu, 0x2FFC), start);
        battery = Some(emu.sram()[..0x1000].to_vec());
    }
    let kept = battery.unwrap();
    assert_eq!(kept[..4], 0x1234_5678u32.to_le_bytes());
    assert_eq!(kept[0xFFC..], 3u32.to_le_bytes());
}

fn with_memory(pages: u32, rest: &str) -> String {
    format!(
        "(module (memory (export \"memory\") {pages}) {rest}
          (func (export \"snes_boot\"))
          (func (export \"snes_ppu_ptr\") (result i32) (i32.const 256))
          (func (export \"snes_step\") (param i32 i32) (result i32) (i32.const 0)))"
    )
}

#[test]
fn a_game_with_more_memory_than_the_console_is_not_built() {
    assert!(compile(&with_memory(1, "")).is_ok());
    for pages in [2, 8, 9, 200] {
        let error = compile(&with_memory(pages, "")).unwrap_err().to_string();
        let needs = (pages * 65_536).to_string();
        assert!(
            error.contains(&needs) && error.contains("122880"),
            "{error}"
        );
    }
    let wasm = wat::parse_str(with_memory(
        2,
        "(global (export \"__heap_base\") i32 (i32.const 70000))",
    ))
    .unwrap();
    let build = |memory| aot::compile(&wasm, "M", Region::NorthAmerica, 0, Some(memory));
    assert!(build(122_880).is_ok(), "what is above the data can be less");
    let error = build(65_536).unwrap_err().to_string();
    assert!(
        error.contains("70000") && error.contains("65536"),
        "{error}"
    );
}

#[test]
fn a_game_whose_functions_need_more_stack_than_there_is_is_not_built() {
    // 1,000 numbers of 64 bits that are all needed at the end.
    let locals = "i64 ".repeat(1_000);
    let set: String = (1..=1_000)
        .map(|i| format!("(local.set {i} (i64.load (i32.add (local.get 0) (i32.const {i}))))"))
        .collect();
    let sum = (1..=1_000).fold(String::from("(i64.const 0)"), |sum, i| {
        format!("(i64.xor {sum} (local.get {i}))")
    });
    let text = format!(
        "(module (memory (export \"memory\") 1)
          (func $many (param i32) (result i64) (local {locals}) {set} {sum})
          (func (export \"snes_boot\") (i64.store (i32.const 0) (call $many (i32.const 0))))
          (func (export \"snes_ppu_ptr\") (result i32) (i32.const 256))
          (func (export \"snes_step\") (param i32 i32) (result i32) (i32.const 0)))"
    );
    let error = compile(&text).unwrap_err().to_string();
    assert!(error.contains("bytes for their variables"), "{error}");
}
