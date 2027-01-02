//! A jump table works wherever it lands in the cartridge, also where its code goes on in the next ROM bank.

use build_gameboy::emu::GameboyEmulator;
use build_gameboy::wasm_aot::compile_test_rom;

const ROM_BANK: usize = 0x4000;
const TABLE: &str = r#"
  (block (block (block (block (block
    (br_table 0 1 2 3 4 (local.get 0)))
    (return (i32.const 100)))
    (return (i32.const 101)))
    (return (i32.const 102)))
    (return (i32.const 103)))"#;
const CASES: [(u32, u32); 7] = [
    (0, 100),
    (1, 101),
    (2, 102),
    (3, 103),
    (4, 999),
    (0x1_0002, 999),
    (u32::MAX, 999),
];

/// A cartridge whose last function has `long` and `short` instructions of padding, which do not run, and then `body`.
/// It adds up what the function returns for each of [`CASES`].
fn cartridge(long: usize, short: usize, body: &str) -> (Vec<u8>, u16, usize) {
    let padding =
        "(global.set 0 (i32.const 7))".repeat(long) + &"(global.set 0 (local.get 0))".repeat(short);
    let calls: String = CASES
        .iter()
        .map(|(index, _)| {
            format!(
                "(local.set 0 (i32.add (i32.mul (local.get 0) (i32.const 31)) (call $table (i32.const {index}))))"
            )
        })
        .collect();
    let wasm = wat::parse_str(format!(
        r#"(module (memory 1 1) (global (mut i32) (i32.const 0))
          (func (export "run") (param i32) (result i32) {calls} (local.get 0))
          (func $table (param i32) (result i32)
            (if (global.get 0) (then {padding}))
            {body}
            (i32.const 999)))"#
    ))
    .unwrap();
    compile_test_rom(&wasm, "run", 0).unwrap()
}

/// How many bytes of its first bank of code (bank 2) a cartridge uses.
fn used(rom: &[u8]) -> usize {
    let bank = &rom[2 * ROM_BANK..3 * ROM_BANK];
    bank.iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |i| i + 1)
}

#[test]
fn a_jump_table_works_at_every_place_around_the_edge_of_a_rom_bank() {
    let size = |long, short, body| used(&cartridge(long, short, body).0);
    let empty = size(0, 0, "");
    let (long, short) = (size(1, 0, "") - empty, size(0, 1, "") - empty);
    let table = size(0, 0, TABLE) - empty;
    let expected = CASES.iter().fold(0u32, |sum, (_, arm)| {
        sum.wrapping_mul(31).wrapping_add(*arm)
    });

    // From a table that ends before the edge to one that starts after it, each place a few bytes on. What `empty` has
    // after the table and the code to change banks are in the margin.
    const MARGIN: usize = 40;
    let first = (ROM_BANK - MARGIN - empty - table) / long;
    let last = (ROM_BANK + MARGIN - empty) / long;
    let mut split = 0;
    let mut wrong = Vec::new();
    for place in (first..last).flat_map(|n| [0, 1, 2, 3].map(|m| (n, m))) {
        let (rom, done, result) = cartridge(place.0, place.1, TABLE);
        let start = empty + place.0 * long + place.1 * short;
        let end = start + table;
        split += usize::from(start + MARGIN < ROM_BANK && end > ROM_BANK + MARGIN);
        let mut emu = GameboyEmulator::from_rom(rom).unwrap();
        emu.run_until_pc(done, 1_000_000).unwrap();
        let got = u32::from_le_bytes([0, 1, 2, 3].map(|i| emu.read_wram(result + i)));
        if got != expected {
            wrong.push(place);
        }
    }
    assert!(split >= 20, "only {split} tables were over the edge");
    assert!(
        wrong.is_empty(),
        "{} of them went wrong: {wrong:?}",
        wrong.len()
    );
}
