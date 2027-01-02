//! Differential tests comparing WebAssembly modules executed in `wasmi` against
//! AOT-compiled Sharp SM83 `.gb` cartridges executed on `GameboyEmulator`.

use build_gameboy::emu::GameboyEmulator;
use build_gameboy::wasm_aot::compile_test_rom;
use wasmi::{Engine, Linker, Module, Store};

fn eval_wasmi_u32(wasm: &[u8], func: &str, arg: u32) -> u32 {
    let engine = Engine::default();
    let module = Module::new(&engine, wasm).unwrap();
    let mut store = Store::new(&engine, ());
    let linker = Linker::new(&engine);
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    let f = instance.get_typed_func::<u32, u32>(&store, func).unwrap();
    f.call(&mut store, arg).unwrap()
}

fn eval_sm83_u32(wasm: &[u8], func: &str, arg: u32) -> u32 {
    let (rom, done_pc, result_wram_offset) = compile_test_rom(wasm, func, arg).unwrap();
    let mut emu = GameboyEmulator::from_rom(rom).unwrap();
    emu.run_until_pc(done_pc, 5_000_000).unwrap();
    u32::from_le_bytes([
        emu.read_wram(result_wram_offset),
        emu.read_wram(result_wram_offset + 1),
        emu.read_wram(result_wram_offset + 2),
        emu.read_wram(result_wram_offset + 3),
    ])
}

fn assert_parity(wat_src: &str, func: &str, inputs: &[u32]) {
    let wasm = wat::parse_str(wat_src).unwrap();
    for &arg in inputs {
        let expected = eval_wasmi_u32(&wasm, func, arg);
        let actual = eval_sm83_u32(&wasm, func, arg);
        assert_eq!(
            actual, expected,
            "SM83 mismatch for {func}({arg:#x}): sm83={actual:#x}, wasmi={expected:#x}"
        );
    }
}

#[test]
fn i32_alu_shifts_rotates_bitcounts_and_signed_divisions_match_wasmi() {
    let wat = r#"
    (module
      (func (export "compute") (param $x i32) (result i32)
        (local $a i32)
        (local $b i32)
        (local.set $a (i32.sub (i32.mul (local.get $x) (i32.const -37)) (i32.const 1029)))
        (local.set $b (i32.rotl (i32.xor (local.get $a) (i32.const 0x5A5AA5A5)) (i32.const 7)))
        (i32.add
          (i32.add
            (i32.div_s (local.get $a) (i32.const -13))
            (i32.rem_s (local.get $a) (i32.const -13)))
          (i32.add
            (i32.shr_s (local.get $b) (i32.const 5))
            (i32.add
              (i32.clz (local.get $x))
              (i32.add (i32.ctz (local.get $x)) (i32.popcnt (local.get $b))))))
      )
    )
    "#;
    assert_parity(
        wat,
        "compute",
        &[0, 1, 7, 42, 0x8000_0000, 0xFFFF_FFFE, 123_456],
    );
}

#[test]
fn i64_q16_16_fixed_point_mul_div_shifts_and_comparisons_match_wasmi() {
    let wat = r#"
    (module
      (func $fx_mul (param $a i32) (param $b i32) (result i32)
        (i32.wrap_i64
          (i64.shr_s
            (i64.mul (i64.extend_i32_s (local.get $a)) (i64.extend_i32_s (local.get $b)))
            (i64.const 16)))
      )
      (func $fx_div (param $a i32) (param $b i32) (result i32)
        (i32.wrap_i64
          (i64.div_s
            (i64.shl (i64.extend_i32_s (local.get $a)) (i64.const 16))
            (i64.extend_i32_s (local.get $b))))
      )
      (func (export "fx_pipeline") (param $x i32) (result i32)
        (local $prod i32)
        (local $quot i32)
        (local.set $prod (call $fx_mul (local.get $x) (i32.const -98304))) ;; * -1.5
        (local.set $quot (call $fx_div (local.get $prod) (i32.const 196608))) ;; / 3.0
        (select
          (i32.add (local.get $quot) (i32.const 100))
          (i32.sub (local.get $quot) (i32.const 100))
          (i64.lt_s
            (i64.extend_i32_s (local.get $quot))
            (i64.const 0)))
      )
    )
    "#;
    assert_parity(
        wat,
        "fx_pipeline",
        &[
            0,
            65536,
            (-65536i32) as u32,
            12 * 65536 + 16384,
            (-25i32 * 65536) as u32,
        ],
    );
}

#[test]
fn loops_br_table_stack_unwinding_call_indirect_and_bank_crossing_memory_match_wasmi() {
    let wat = r#"
    (module
      (memory 2)
      (data (i32.const 8188) "\11\22\33\44\55\66\77\88")
      (type $unary (func (param i32) (result i32)))
      (table 3 funcref)
      (elem (i32.const 0) $op0 $op1 $op2)

      (func $op0 (param $v i32) (result i32) (i32.add (local.get $v) (i32.const 10)))
      (func $op1 (param $v i32) (result i32) (i32.mul (local.get $v) (i32.const 3)))
      (func $op2 (param $v i32) (result i32)
        (block $out (result i32)
          (i32.add
            (i32.const 999)
            (block $b0 (result i32)
              (drop
                (block $b1 (result i32)
                  (i32.const 77)
                  (i32.and (local.get $v) (i32.const 3))
                  (br_table $b0 $b1 $out)))
              (br $out (i32.const 55)))))
      )

      (func (export "complex") (param $n i32) (result i32)
        (local $i i32)
        (local $acc i32)
        ;; Read 64-bit value straddling 8 KiB MBC5 SRAM bank 0 / bank 1 boundary (8188..8196)
        (local.set $acc
          (i32.xor
            (i32.load (i32.const 8188))
            (i32.load (i32.const 8192))))
        ;; Test memory.fill and memory.copy across bank boundary
        (memory.fill (i32.const 8180) (i32.const 0xAB) (i32.const 6))
        (memory.copy (i32.const 8190) (i32.const 8180) (i32.const 6))
        (local.set $acc (i32.add (local.get $acc) (i32.load16_s (i32.const 8191))))

        (block $break
          (loop $top
            (br_if $break (i32.ge_u (local.get $i) (local.get $n)))
            (local.set $acc
              (i32.add
                (local.get $acc)
                (call_indirect (type $unary)
                  (local.get $i)
                  (i32.rem_u (local.get $i) (i32.const 3)))))
            (local.set $i (i32.add (local.get $i) (i32.const 1)))
            (br $top)))
        (local.get $acc)
      )
    )
    "#;
    assert_parity(wat, "complex", &[0, 1, 5, 14]);
}
