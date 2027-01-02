//! Differential tests comparing `wasmi` against native Wasm-to-Z80 AOT machine code on `SmsMachine`.

use build_sms::aot::compile_wasm_test_rom;
use build_sms::emu::SmsMachine;
use build_sms::rom::SmsRegion;

const DIFF_WAT: &str = r#"
(module
  (type $unary (func (param i32) (result i32)))
  (memory (export "memory") 2 4)
  (global $acc (mut i32) (i32.const 100))

  (func $double (type $unary) (param $x i32) (result i32)
    (i32.mul (local.get $x) (i32.const 2))
  )
  (func $square_plus_one (type $unary) (param $x i32) (result i32)
    (i32.add (i32.mul (local.get $x) (local.get $x)) (i32.const 1))
  )
  (func $neg_three (type $unary) (param $x i32) (result i32)
    (i32.sub (i32.const 0) (i32.mul (local.get $x) (i32.const 3)))
  )

  (table 3 funcref)
  (elem (i32.const 0) $double $square_plus_one $neg_three)

  ;; Q16.16 fixed-point multiply + signed division + rotations + bit counts + sign extensions.
  (func (export "fx_math") (param $a i32) (param $b i32) (result i32)
    (local $prod i64)
    (local $q i32)
    (local $bits i32)
    (local $ext i32)
    (local.set $prod
      (i64.shr_s
        (i64.mul (i64.extend_i32_s (local.get $a)) (i64.extend_i32_s (local.get $b)))
        (i64.const 16)))
    (local.set $q (i32.wrap_i64 (local.get $prod)))
    (local.set $bits
      (i32.add
        (i32.add (i32.clz (local.get $a)) (i32.ctz (i32.or (local.get $b) (i32.const 8))))
        (i32.popcnt (i32.rotl (local.get $a) (i32.const 5)))))
    (local.set $ext
      (i32.add
        (i32.extend8_s (local.get $a))
        (i32.extend16_s (local.get $b))))
    (i32.add
      (i32.sub
        (local.get $q)
        (i32.div_s (local.get $a) (i32.const -7)))
      (i32.add (local.get $bits) (local.get $ext)))
  )

  ;; 64-bit signed/unsigned division, remainder, shifts and comparisons.
  (func (export "i64_torture") (param $x i32) (param $y i32) (result i32)
    (local $a i64)
    (local $b i64)
    (local $q i64)
    (local $r i64)
    (local.set $a
      (i64.or
        (i64.shl (i64.extend_i32_s (local.get $x)) (i64.const 20))
        (i64.extend_i32_u (local.get $y))))
    (local.set $b (i64.add (i64.extend32_s (i64.extend_i32_s (local.get $y))) (i64.const 0x13579)))
    (if (i64.eqz (local.get $b))
      (then (local.set $b (i64.const 17))))
    (local.set $q (i64.div_s (local.get $a) (local.get $b)))
    (local.set $r (i64.rem_s (local.get $a) (local.get $b)))
    (i32.xor
      (i32.wrap_i64 (local.get $q))
      (i32.add
        (i32.wrap_i64 (local.get $r))
        (i32.wrap_i64 (i64.rotr (local.get $a) (i64.const 13)))))
  )

  ;; br_table + call_indirect + global mutation + loop.
  (func (export "dispatch_and_branch") (param $sel i32) (param $val i32) (result i32)
    (local $out i32)
    (local $i i32)
    (block $b3
      (block $b2
        (block $b1
          (block $b0
            (br_table $b0 $b1 $b2 $b3 (local.get $sel)))
          (local.set $out (call_indirect (type $unary) (local.get $val) (i32.const 0)))
          (br $b3))
        (local.set $out (call_indirect (type $unary) (local.get $val) (i32.const 1)))
        (br $b3))
      (local.set $out (call_indirect (type $unary) (local.get $val) (i32.const 2)))
      (br $b3))
    (if (i32.ge_s (local.get $sel) (i32.const 3))
      (then (local.set $out (i32.add (local.get $val) (i32.const 999)))))
    (local.set $i (i32.const 0))
    (block $done
      (loop $again
        (br_if $done (i32.ge_u (local.get $i) (i32.const 5)))
        (global.set $acc (i32.add (global.get $acc) (local.get $i)))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $again)))
    (i32.add (local.get $out) (global.get $acc))
  )

  ;; 16 KiB Sega Mapper Cart RAM bank boundary straddling loads, stores, memory.fill, memory.copy, and memory.grow!
  (func (export "bank_boundary_mem") (param $seed i32) (result i32)
    (local $old_pages i32)
    (local $v32 i32)
    (local $v64 i64)
    ;; Grow from 2 pages (128 KiB = 8 banks) by 1 page -> 3 pages (192 KiB = 12 banks)
    (local.set $old_pages (memory.grow (i32.const 1)))
    ;; Store 32-bit word straddling Bank 0 (0x3FFE..0x3FFF) and Bank 1 (0x4000..0x4001)
    (i32.store (i32.const 16382) (i32.xor (local.get $seed) (i32.const 0x12345678)))
    ;; Store 64-bit word straddling Bank 1 (0x7FFD..0x7FFF) and Bank 2 (0x8000..0x8004)
    (i64.store (i32.const 32765) (i64.const 0x0123456789ABCDEF))
    ;; Bulk memory.fill across Bank 2 -> Bank 3 boundary (49140..49172, crossing 49152 = 0xC000)
    (memory.fill (i32.const 49140) (i32.const 0x5A) (i32.const 32))
    ;; Bulk memory.copy from Bank 0/1 straddle (16380..16392) to newly grown Page 2 (131068..131080, crossing 131072 = Bank 8!)
    (memory.copy (i32.const 131068) (i32.const 16380) (i32.const 12))
    (local.set $v32 (i32.load (i32.const 131070)))
    (local.set $v64 (i64.load (i32.const 32765)))
    (i32.add
      (i32.add (local.get $v32) (i32.load8_u (i32.const 49155)))
      (i32.add
        (i32.mul (local.get $old_pages) (i32.const 1000))
        (i32.wrap_i64 (i64.shr_u (local.get $v64) (i64.const 24)))))
  )
)
"#;

fn eval_wasmi(wasm: &[u8], func_name: &str, args: &[i32]) -> i32 {
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, wasm).unwrap();
    let mut store = wasmi::Store::new(&engine, ());
    let linker = wasmi::Linker::<()>::new(&engine);
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    let func = instance.get_func(&store, func_name).unwrap();
    let wasm_args: Vec<wasmi::Val> = args.iter().map(|&v| wasmi::Val::I32(v)).collect();
    let mut results = [wasmi::Val::I32(0)];
    func.call(&mut store, &wasm_args, &mut results).unwrap();
    match &results[0] {
        wasmi::Val::I32(v) => *v,
        other => panic!("unexpected result {other:?}"),
    }
}

#[test]
fn z80_aot_matches_wasmi_on_fx_q16_16_i64_br_table_call_indirect_and_16kb_ram_boundaries() {
    let wasm = wat::parse_str(DIFF_WAT).unwrap();
    for &(a, b) in &[
        (65_536, 98_304),
        (-131_072, 49_152),
        (0x007F_8123, -0x0012_3456),
        (-1, -1),
        (123, 0),
    ] {
        let expected_fx = eval_wasmi(&wasm, "fx_math", &[a, b]);
        let rom_fx = compile_wasm_test_rom(&wasm, "fx_math", &[a, b], SmsRegion::Export).unwrap();
        let mut m_fx = SmsMachine::from_rom(rom_fx).unwrap();
        let got_fx = m_fx.run_test_result(500_000).unwrap();
        assert_eq!(got_fx, expected_fx, "fx_math({a}, {b}) mismatch");

        let expected_64 = eval_wasmi(&wasm, "i64_torture", &[a, b]);
        let rom_64 =
            compile_wasm_test_rom(&wasm, "i64_torture", &[a, b], SmsRegion::Export).unwrap();
        let mut m_64 = SmsMachine::from_rom(rom_64).unwrap();
        let got_64 = m_64.run_test_result(500_000).unwrap();
        assert_eq!(got_64, expected_64, "i64_torture({a}, {b}) mismatch");
    }

    for sel in 0..=4 {
        let val = -17 + sel * 11;
        let expected = eval_wasmi(&wasm, "dispatch_and_branch", &[sel, val]);
        let rom =
            compile_wasm_test_rom(&wasm, "dispatch_and_branch", &[sel, val], SmsRegion::Export)
                .unwrap();
        let mut machine = SmsMachine::from_rom(rom).unwrap();
        let got = machine.run_test_result(500_000).unwrap();
        assert_eq!(got, expected, "dispatch_and_branch({sel}, {val}) mismatch");
    }

    let expected_mem = eval_wasmi(&wasm, "bank_boundary_mem", &[0x2468_ACE1]);
    let rom_mem = compile_wasm_test_rom(
        &wasm,
        "bank_boundary_mem",
        &[0x2468_ACE1],
        SmsRegion::Export,
    )
    .unwrap();
    let mut m_mem = SmsMachine::from_rom(rom_mem).unwrap();
    let got_mem = m_mem.run_test_result(500_000).unwrap();
    assert_eq!(got_mem, expected_mem, "16 KiB RAM boundary test mismatch");
}
