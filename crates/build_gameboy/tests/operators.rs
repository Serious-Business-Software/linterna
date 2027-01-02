//! Every integer operator, load, store and block operation gives what `wasmi` gives, for values at the edges of bytes
//! and words and for addresses at the edges of pages and RAM banks.

use build_gameboy::emu::GameboyEmulator;
use build_gameboy::wasm_aot::compile_test_rom;
use wasmi::{Engine, Linker, Module, Store};

const VALUES: [u64; 20] = [
    0,
    1,
    2,
    7,
    8,
    31,
    0x7F,
    0x80,
    0xFF,
    0x100,
    0x1234,
    0x7FFF,
    0x8000,
    0xFFFF,
    0x0001_0000,
    0x7FFF_FFFF,
    0x8000_0000,
    0xFFFF_FFFE,
    0x8000_0000_0000_0000,
    0xFFFF_FFFF_FFFF_FFF9,
];

/// Runs `run(0)` of a module in both, and fails with `name` when they differ.
fn same(name: &str, wat: &str) {
    let wasm = wat::parse_str(wat).unwrap_or_else(|e| panic!("{name}: {e}"));
    let engine = Engine::default();
    let mut store = Store::new(&engine, ());
    let module = Module::new(&engine, &wasm[..]).unwrap();
    let instance = Linker::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .unwrap();
    let run = instance.get_typed_func::<u32, u32>(&store, "run").unwrap();
    let expected = run.call(&mut store, 0).unwrap();

    let (rom, done, result) = compile_test_rom(&wasm, "run", 0).unwrap();
    let mut emu = GameboyEmulator::from_rom(rom).unwrap();
    emu.run_until_pc(done, 60_000_000)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    let actual = u32::from_le_bytes([0, 1, 2, 3].map(|i| emu.read_wram(result + i)));
    assert_eq!(actual, expected, "{name}");
}

/// A module that folds `value` (an i64) over all pairs of [`VALUES`], in `$a` and `$b` (i64) and `$x` and `$y` (i32).
fn over_pairs(value: &str) -> String {
    let data: String = VALUES
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .map(|byte| format!("\\{byte:02x}"))
        .collect();
    let end = VALUES.len() * 8;
    format!(
        r#"(module (memory 1) (data (i32.const 0) "{data}")
          (func (export "run") (param i32) (result i32)
            (local $i i32) (local $j i32) (local $a i64) (local $b i64) (local $x i32) (local $y i32)
            (local $sum i64)
            (loop $outer
              (local.set $a (i64.load (local.get $i)))
              (local.set $x (i32.wrap_i64 (local.get $a)))
              (local.set $j (i32.const 0))
              (loop $inner
                (local.set $b (i64.load (local.get $j)))
                (local.set $y (i32.wrap_i64 (local.get $b)))
                (local.set $sum (i64.add
                  (i64.rotl (local.get $sum) (i64.const 1))
                  {value}))
                (br_if $inner (i32.lt_u
                  (local.tee $j (i32.add (local.get $j) (i32.const 8))) (i32.const {end}))))
              (br_if $outer (i32.lt_u
                (local.tee $i (i32.add (local.get $i) (i32.const 8))) (i32.const {end}))))
            (i32.add
              (i32.wrap_i64 (local.get $sum))
              (i32.wrap_i64 (i64.shr_u (local.get $sum) (i64.const 32))))))"#
    )
}

#[test]
fn binary_operators() {
    for op in [
        "add", "sub", "mul", "and", "or", "xor", "shl", "shr_s", "shr_u", "rotl", "rotr",
    ] {
        same(
            op,
            &over_pairs(&format!("(i64.{op} (local.get $a) (local.get $b))")),
        );
        let value = format!("(i64.extend_i32_u (i32.{op} (local.get $x) (local.get $y)))");
        same(op, &over_pairs(&value));
    }
}

#[test]
fn comparisons_as_values_and_as_conditions() {
    for op in [
        "eq", "ne", "lt_s", "lt_u", "gt_s", "gt_u", "le_s", "le_u", "ge_s", "ge_u",
    ] {
        for (ty, a, b) in [("i32", "$x", "$y"), ("i64", "$a", "$b")] {
            let name = format!("{ty}.{op}");
            let test = format!("({name} (local.get {a}) (local.get {b}))");
            same(&name, &over_pairs(&format!("(i64.extend_i32_u {test})")));
            let value =
                format!("(if (result i64) {test} (then (i64.const 5)) (else (i64.const -9)))");
            same(&name, &over_pairs(&value));
            let value = format!("(select (local.get $a) (local.get $b) (i32.eqz {test}))");
            same(&name, &over_pairs(&value));
        }
    }
}

#[test]
fn divisions() {
    for op in ["div_s", "div_u", "rem_s", "rem_u"] {
        // Without zero, and without the quotient that is too large, both of which trap.
        let value = format!(
            "(i64.{op} (local.get $a) (i64.or (i64.shr_u (local.get $b) (i64.const 1)) (i64.const 1)))"
        );
        same(op, &over_pairs(&value));
        let value = format!("(i64.{op} (i64.const 1234567) (i64.or (local.get $b) (i64.const 1)))");
        same(op, &over_pairs(&value));
        let value = format!(
            "(i64.extend_i32_s (i32.{op} (local.get $x) (i32.or (i32.shr_u (local.get $y) (i32.const 1)) (i32.const 1))))"
        );
        same(op, &over_pairs(&value));
        let value = format!(
            "(i64.extend_i32_s (i32.{op} (i32.const 54321) (i32.or (local.get $y) (i32.const 1))))"
        );
        same(op, &over_pairs(&value));
    }
}

#[test]
fn operators_with_one_operand() {
    for (op, arg) in [
        ("i32.clz", "$x"),
        ("i32.ctz", "$x"),
        ("i32.popcnt", "$x"),
        ("i32.extend8_s", "$x"),
        ("i32.extend16_s", "$x"),
        ("i32.eqz", "$x"),
        ("i32.wrap_i64", "$a"),
        ("i64.eqz", "$a"),
    ] {
        let value = format!("(i64.extend_i32_s ({op} (local.get {arg})))");
        same(op, &over_pairs(&value));
    }
    for (op, arg) in [
        ("i64.clz", "$a"),
        ("i64.ctz", "$a"),
        ("i64.popcnt", "$a"),
        ("i64.extend8_s", "$a"),
        ("i64.extend16_s", "$a"),
        ("i64.extend32_s", "$a"),
        ("i64.extend_i32_s", "$x"),
        ("i64.extend_i32_u", "$x"),
    ] {
        same(op, &over_pairs(&format!("({op} (local.get {arg}))")));
    }
}

/// Runs `body`, which has an address in `$at` and a sum in `$sum`, around the edge of a page, of a RAM bank and of a
/// WebAssembly page, in memory filled with a pattern.
fn at_edges(body: &str) -> String {
    let around: String = [0x0100, 0x2000, 0x1_0000]
        .iter()
        .map(|edge| {
            format!(
                "(local.set $at (i32.const {}))
                (loop $next {body}
                  (br_if $next (i32.lt_u
                    (local.tee $at (i32.add (local.get $at) (i32.const 1))) (i32.const {}))))",
                edge - 10,
                edge + 3
            )
        })
        .collect();
    format!(
        r#"(module (memory 2) (func (export "run") (param i32) (result i32)
          (local $at i32) (local $sum i64) (local $i i32)
          (loop $fill
            (i32.store8 offset=0xE0 (local.get $i) (i32.mul (local.get $i) (i32.const 0x9D)))
            (i32.store8 offset=0x1FE0 (local.get $i) (i32.mul (local.get $i) (i32.const 0x8B)))
            (i32.store8 offset=0xFFE0 (local.get $i) (i32.mul (local.get $i) (i32.const 0xC7)))
            (br_if $fill (i32.lt_u
              (local.tee $i (i32.add (local.get $i) (i32.const 1))) (i32.const 64))))
          {around}
          (i32.add
            (i32.wrap_i64 (local.get $sum))
            (i32.wrap_i64 (i64.shr_u (local.get $sum) (i64.const 32))))))"#
    )
}

const ADD_TO_SUM: &str = "(local.set $sum (i64.add (i64.rotl (local.get $sum) (i64.const 3))";

#[test]
fn loads_at_every_edge() {
    for op in [
        "load", "load8_s", "load8_u", "load16_s", "load16_u", "load32_s", "load32_u",
    ] {
        for offset in [0, 3, 0x104] {
            let load = format!("{op} offset={offset} (local.get $at)");
            same(&load, &at_edges(&format!("{ADD_TO_SUM} (i64.{load})))")));
            if !op.contains("32") {
                let value = format!("{ADD_TO_SUM} (i64.extend_i32_s (i32.{load}))))");
                same(&load, &at_edges(&value));
            }
        }
    }
}

#[test]
fn stores_at_every_edge() {
    for op in ["store", "store8", "store16", "store32"] {
        for offset in [0, 3, 0x104] {
            let store = format!("{op} offset={offset} (local.get $at)");
            let back = format!(
                "{ADD_TO_SUM} (i64.xor
                  (i64.load offset={offset} (i32.sub (local.get $at) (i32.const 4)))
                  (i64.load offset={offset} (i32.add (local.get $at) (i32.const 4))))))"
            );
            let value = "(i64.add (local.get $sum) (i64.const 0x0123456789ABCDEF))";
            same(&store, &at_edges(&format!("(i64.{store} {value}) {back}")));
            if op != "store32" {
                let body = format!("(i32.{store} (i32.wrap_i64 {value})) {back}");
                same(&store, &at_edges(&body));
            }
        }
    }
}

#[test]
fn blocks_of_memory_are_copied_and_filled_over_every_edge() {
    let back = format!(
        "{ADD_TO_SUM} (i64.xor
          (i64.load (i32.sub (local.get $at) (i32.const 12)))
          (i64.xor (i64.load (i32.sub (local.get $at) (i32.const 4))) (i64.load (i32.add (local.get $at) (i32.const 8)))))))"
    );
    for len in [0, 1, 2, 9, 20, 300] {
        for (to, from) in [(0, 5), (5, 0), (0, 0x4000), (0x4000, 0), (0, 0)] {
            let copy = format!(
                "(memory.copy (i32.add (local.get $at) (i32.const {to}))
                  (i32.add (local.get $at) (i32.const {from})) (i32.const {len}))"
            );
            same(&copy, &at_edges(&format!("{copy} {back}")));
        }
        let fill = format!("(memory.fill (local.get $at) (local.get $at) (i32.const {len}))");
        same(&fill, &at_edges(&format!("{fill} {back}")));
    }
}

#[test]
fn constants_globals_and_calls_keep_both_widths() {
    let wat = r#"(module
      (global $g (mut i32) (i32.const -77)) (global $h (mut i64) (i64.const -0x123456789A))
      (func $mix (param i32 i64 i32) (result i64) (local i64 i32)
        (local.set 3 (i64.sub (local.get 1) (i64.extend_i32_s (local.get 0))))
        (local.set 4 (i32.sub (local.get 2) (local.get 4)))
        (global.set $h (i64.xor (global.get $h) (local.get 3)))
        (global.set $g (i32.add (global.get $g) (local.tee 4 (i32.const 0x01FF00FF))))
        (i64.add (local.get 3) (i64.extend_i32_u (local.get 4))))
      (func $down (param i32) (result i32)
        (if (result i32) (local.get 0)
          (then (i32.add (local.get 0) (call $down (i32.sub (local.get 0) (i32.const 1)))))
          (else (i32.const 0))))
      (func (export "run") (param i32) (result i32)
        (i32.add (call $down (i32.const 30)) (i32.add (global.get $g) (i32.wrap_i64
          (i64.add (global.get $h)
            (call $mix (i32.const -3) (i64.const 0x7766554433221100) (i32.const 0x10000))))))))"#;
    same("calls", wat);
}

#[test]
fn offsets_reach_the_second_page() {
    let wat = r#"(module (memory 2) (func (export "run") (param $i i32) (result i32)
      (loop $next
        (i64.store offset=0x11FF8 (local.get $i) (i64.mul (i64.extend_i32_u (local.get $i)) (i64.const 0x9E3779B97F4A7C15)))
        (i32.store8 offset=0x10000 (local.get $i) (local.get $i))
        (br_if $next (i32.lt_u (local.tee $i (i32.add (local.get $i) (i32.const 3))) (i32.const 300))))
      (i32.add (i32.load offset=0x10000 (i32.const 99)) (i32.add
        (i32.load offset=0x11FF8 (i32.const 6)) (i32.load (i32.const 0x12000))))))"#;
    same("offsets", wat);
}

#[test]
fn a_constant_on_the_right() {
    for value in VALUES {
        for op in ["add", "sub", "and", "or", "xor", "shl", "shr_s", "shr_u"] {
            let i32_op = format!("i32.{op} (local.get $x) (i32.const {})", value as u32);
            same(
                &i32_op,
                &over_pairs(&format!("(i64.extend_i32_u ({i32_op}))")),
            );
            let i64_op = format!("i64.{op} (local.get $a) (i64.const {value})");
            same(&i64_op, &over_pairs(&format!("({i64_op})")));
        }
    }
}
