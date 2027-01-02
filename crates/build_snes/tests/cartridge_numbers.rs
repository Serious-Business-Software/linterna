//! Every operation with whole numbers gives the same on the cartridge as in a Wasm interpreter, for the numbers where
//! carries, signs and words go wrong, and when one of them is a constant that the compiler knows.

use build_snes::emulator::SnesEmulator;
use build_snes::{Region, compile_wasm_to_snes_rom};

/// Where the program's memory starts in work RAM.
const MEMORY: usize = 0x2000;

const NUMBERS: [u64; 16] = [
    0,
    1,
    u64::MAX,
    2,
    7,
    31,
    0xFF,
    0x8000,
    0xFFFF,
    0x1_0000,
    0x7FFF_FFFF,
    0x8000_0000,
    0xFFFF_FF9C,
    0x7FFF_FFFF_FFFF_FFFF,
    0x8000_0000_0000_0000,
    0x1234_5678_9ABC_DEF1,
];

/// Runs the same program in an interpreter and on the console, and compares all of their memory.
fn same_everywhere(name: &str, functions: &str, boot: &str) {
    let numbers: String = NUMBERS
        .iter()
        .flat_map(|n| n.to_le_bytes())
        .map(|b| format!("\\{b:02x}"))
        .collect();
    let text = format!(
        "(module
          (memory (export \"memory\") 1)
          (data (i32.const 4096) \"{numbers}\")
          {functions}
          (func (export \"snes_boot\") {boot})
          (func (export \"snes_ppu_ptr\") (result i32) (i32.const 64))
          (func (export \"snes_step\") (param i32 i32) (result i32) (i32.const 0)))"
    );
    let wasm = wat::parse_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));

    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, &wasm[..]).unwrap();
    let mut store = wasmi::Store::new(&engine, ());
    let instance = wasmi::Linker::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .unwrap();
    let start = instance.get_typed_func::<(), ()>(&store, "snes_boot");
    start.unwrap().call(&mut store, ()).unwrap();
    let memory = instance.get_memory(&store, "memory").unwrap();
    let wanted = memory.data(&store);

    let rom = compile_wasm_to_snes_rom(&wasm, "NUMBERS", Region::NorthAmerica, 0).unwrap();
    let mut emu = SnesEmulator::power_on(rom, 0xA5, None);
    emu.boot().unwrap();
    let found = &emu.wram()[MEMORY..MEMORY + 0x1_0000];
    let wrong = (0..wanted.len()).find(|i| found[*i] != wanted[*i]);
    if let Some(at) = wrong {
        let at = at & !7;
        panic!(
            "{name}: {:02x?} and not {:02x?} at {at:#x}",
            &found[at..at + 8],
            &wanted[at..at + 8]
        );
    }
}

/// A program that does `op` for all pairs of numbers, from 0x2000 on, and then for all numbers with each as a constant.
fn for_all_pairs(ty: &str, op: &str, result: &str, without: &[u64]) {
    let constants: String = NUMBERS
        .iter()
        .enumerate()
        .filter(|(_, n)| !without.contains(&if ty == "i32" { **n & 0xFFFF_FFFF } else { **n }))
        .map(|(i, n)| {
            let n = if ty == "i32" { *n as u32 as i32 as i64 } else { *n as i64 };
            format!(
                "({result}.store offset={} (local.get $out) ({ty}.{op} (local.get $x) ({ty}.const {n})))",
                0x4000 + i * 128
            )
        })
        .collect();
    let skip: String = without
        .iter()
        .map(|n| {
            let n = if ty == "i32" {
                *n as u32 as i32 as i64
            } else {
                *n as i64
            };
            format!("(br_if $next ({ty}.eq (local.get $y) ({ty}.const {n})))")
        })
        .collect();
    let functions = format!(
        "(func $all (local $a i32) (local $b i32) (local $out i32) (local $x {ty}) (local $y {ty})
          (loop $rows
            (local.set $x ({ty}.load offset=4096 (local.get $a)))
            (local.set $b (i32.const 0))
            (loop $columns
              (block $next
                (local.set $y ({ty}.load offset=4096 (local.get $b)))
                {skip}
                ({result}.store offset=0x2000 (i32.add (i32.shl (local.get $a) (i32.const 4)) (local.get $b))
                  ({ty}.{op} (local.get $x) (local.get $y))))
              (local.set $b (i32.add (local.get $b) (i32.const 8)))
              (br_if $columns (i32.lt_u (local.get $b) (i32.const 128))))
            (local.set $out (local.get $a))
            {constants}
            (local.set $a (i32.add (local.get $a) (i32.const 8)))
            (br_if $rows (i32.lt_u (local.get $a) (i32.const 128)))))"
    );
    same_everywhere(&format!("{ty}.{op}"), &functions, "(call $all)");
}

#[test]
fn arithmetic_is_right() {
    for ty in ["i32", "i64"] {
        for op in ["add", "sub", "mul", "and", "or", "xor"] {
            for_all_pairs(ty, op, ty, &[]);
        }
    }
}

#[test]
fn shifts_are_right() {
    for ty in ["i32", "i64"] {
        for op in ["shl", "shr_u", "shr_s", "rotl", "rotr"] {
            for_all_pairs(ty, op, ty, &[]);
        }
    }
}

#[test]
fn divisions_are_right() {
    for (ty, minus_one) in [("i32", 0xFFFF_FFFF), ("i64", u64::MAX)] {
        for op in ["div_u", "rem_u", "rem_s"] {
            for_all_pairs(ty, op, ty, &[0]);
        }
        // The smallest number has no opposite.
        for_all_pairs(ty, "div_s", ty, &[0, minus_one]);
    }
}

#[test]
fn comparisons_are_right() {
    for ty in ["i32", "i64"] {
        for op in [
            "eq", "ne", "lt_u", "lt_s", "gt_u", "gt_s", "le_u", "le_s", "ge_u", "ge_s",
        ] {
            for_all_pairs(ty, op, "i32", &[]);
        }
    }
}

#[test]
fn numbers_change_their_size_and_are_counted_right() {
    let mut lines = String::new();
    let mut out = 0x2000;
    for from in 0..NUMBERS.len() {
        let at = 4096 + from * 8;
        for ty in ["i32", "i64"] {
            for op in ["clz", "ctz", "popcnt"] {
                lines += &format!(
                    "({ty}.store (i32.const {out}) ({ty}.{op} ({ty}.load (i32.const {at}))))\n"
                );
                out += 8;
            }
            lines +=
                &format!("(i32.store (i32.const {out}) ({ty}.eqz ({ty}.load (i32.const {at}))))\n");
            out += 8;
        }
        for (ty, loads) in [
            ("i32", &["load8_u", "load8_s", "load16_u", "load16_s"][..]),
            (
                "i64",
                &[
                    "load8_u", "load8_s", "load16_u", "load16_s", "load32_u", "load32_s",
                ],
            ),
        ] {
            for load in loads {
                lines +=
                    &format!("({ty}.store (i32.const {out}) ({ty}.{load} (i32.const {at})))\n");
                out += 8;
            }
        }
        for sign in ["u", "s"] {
            lines += &format!(
                "(i64.store (i32.const {out}) (i64.extend_i32_{sign} (i32.load (i32.const {at}))))\n"
            );
            out += 8;
        }
        for (ty, store) in [
            ("i32", "store8"),
            ("i32", "store16"),
            ("i64", "store8"),
            ("i64", "store16"),
            ("i64", "store32"),
        ] {
            lines += &format!("({ty}.{store} (i32.const {out}) ({ty}.load (i32.const {at})))\n");
            out += 8;
        }
        lines +=
            &format!("(i32.store (i32.const {out}) (i32.wrap_i64 (i64.load (i32.const {at}))))\n");
        out += 8;
    }
    same_everywhere("conversions", "", &lines);
}

#[test]
fn blocks_of_memory_are_copied_and_filled_right() {
    let mut lines = String::new();
    for (i, length) in [0, 1, 2, 3, 127, 128].into_iter().enumerate() {
        let to = 0x2000 + i * 0x200;
        lines += &format!(
            "(memory.fill (i32.const {to}) (i32.const 0x1A5) (i32.const {length}))
             (memory.copy (i32.const {}) (i32.const 4096) (i32.const {length}))
             (memory.copy (i32.const {}) (i32.const 4097) (i32.const {length}))",
            to + 0x80,
            to + 0x101
        );
    }
    // Onto itself, up and down.
    lines += "(memory.copy (i32.const 4099) (i32.const 4096) (i32.const 100))
        (memory.copy (i32.const 4096) (i32.const 4101) (i32.const 99))";
    same_everywhere("memory", "", &lines);
}

#[test]
fn a_number_can_replace_the_address_it_came_from() {
    // The upper word of the difference has to come from the address too, which its lower word replaces.
    let functions = "(func $difference (param $x i32) (param $y i32) (result i32)
          (local.set $x (i32.sub (i32.load (local.get $x)) (i32.load (local.get $y))))
          (i32.add (local.get $x) (i32.shr_u (local.get $x) (i32.const 3))))
        (func $moved (param $x i32) (param $y i32) (result i32)
          (local.set $x (i32.add (i32.shl (local.get $x) (i32.const 16)) (local.get $y)))
          (i32.xor (local.get $x) (i32.shr_u (local.get $x) (i32.const 5))))";
    let mut boot = String::new();
    for i in 0..NUMBERS.len() {
        let (a, b) = (4096 + i * 8, 4096 + (i * 5 + 3) % 16 * 8);
        boot += &format!(
            "(i32.store (i32.const {}) (call $difference (i32.const {a}) (i32.const {b})))
             (i32.store (i32.const {}) (call $moved (i32.load (i32.const {a})) (i32.load (i32.const {b}))))",
            0x2000 + i * 8,
            0x2004 + i * 8
        );
    }
    same_everywhere("addresses", functions, &boot);
}

#[test]
fn a_variable_keeps_off_its_neighbours() {
    // The variable of the first parameter gets a wider number later, and what is next to it must stay.
    let functions = "(func $wide (param $a i64) (param $b i64) (param $c i32) (result i64)
          (if (local.get $c) (then (local.set $a (i64.extend_i32_s (i32.const 0xffff)))))
          (if (result i64) (local.get $c)
            (then (local.set $a (i64.mul (local.get $b) (local.get $a))) (local.get $a))
            (else (i64.const 0))))
        (func $signed (param i32) (result i64)
          (i64.mul (i64.extend_i32_s (i32.const 1)) (i64.const 3)))";
    let boot = "(i64.store (i32.const 0x2000)
          (call $wide (i64.const 99) (i64.const 0x100000001) (i32.const 2)))
        (i64.store (i32.const 0x2008) (call $signed (i32.const 7)))";
    same_everywhere("variables", functions, boot);
}
