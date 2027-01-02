//! End-to-end WebAssembly-to-6507 AOT compiler tests exercising i32 & i64 ops, control flow,
//! br_table, recursive calls, call_indirect, bulk memory, active data segments, and TIA output.

use atari2600::keys;
use atari2600::palette::tia_to_rgb;
use build_atari2600::aot::compile_wasm_to_a26;
use build_atari2600::emulator::Console;

const WAT_PROGRAM: &str = r#"
(module
  (type $unary (func (param i32) (result i32)))
  (memory (export "memory") 1)
  (global $ticks (mut i32) (i32.const 0))
  (global $acc64 (mut i64) (i64.const 10000000000))

  ;; Active data segment at 0x0100: magic bytes [0x12, 0x34, 0x56, 0x78]
  (data (i32.const 256) "\12\34\56\78")

  (table 2 funcref)
  (elem (i32.const 0) $double $triple)

  (func $double (type $unary) (param $x i32) (result i32)
    (i32.mul (local.get $x) (i32.const 2)))

  (func $triple (type $unary) (param $x i32) (result i32)
    (i32.mul (local.get $x) (i32.const 3)))

  ;; Recursive factorial to test cross-bank Wasm call stack & locals preservation
  (func $fact (param $n i32) (result i32)
    (if (result i32) (i32.le_s (local.get $n) (i32.const 1))
      (then (i32.const 1))
      (else
        (i32.mul
          (local.get $n)
          (call $fact (i32.sub (local.get $n) (i32.const 1)))))))

  ;; Exercises i32 + i64 math, bitops, shifts, rotates, clz/ctz/popcnt, br_table, memory.fill/copy
  (func $self_check (result i32)
    (local $v i32)
    (local $w i64)
    ;; Verify active data segment at 256 == 0x78563412
    (if (i32.ne (i32.load (i32.const 256)) (i32.const 0x78563412))
      (then (return (i32.const 1))))

    ;; Verify sub-word signed loads & sign-ext
    (i32.store8 (i32.const 300) (i32.const 0xFE))
    (if (i32.ne (i32.load8_s (i32.const 300)) (i32.const -2))
      (then (return (i32.const 2))))
    (if (i32.ne (i32.extend8_s (i32.const 0x80)) (i32.const -128))
      (then (return (i32.const 3))))

    ;; Verify div_s, rem_s, rotl, rotr, clz, ctz, popcnt
    (if (i32.ne (i32.div_s (i32.const -47) (i32.const 5)) (i32.const -9))
      (then (return (i32.const 4))))
    (if (i32.ne (i32.rem_s (i32.const -47) (i32.const 5)) (i32.const -2))
      (then (return (i32.const 5))))
    (if (i32.ne (i32.rotl (i32.const 0x80000001) (i32.const 1)) (i32.const 3))
      (then (return (i32.const 6))))
    (if (i32.ne (i32.popcnt (i32.const 0xF0F00F0F)) (i32.const 16))
      (then (return (i32.const 7))))
    (if (i32.ne (i32.clz (i32.const 0x00010000)) (i32.const 15))
      (then (return (i32.const 8))))
    (if (i32.ne (i32.ctz (i32.const 0x00010000)) (i32.const 16))
      (then (return (i32.const 9))))

    ;; Verify recursive call: 6! == 720
    (if (i32.ne (call $fact (i32.const 6)) (i32.const 720))
      (then (return (i32.const 10))))

    ;; Verify call_indirect
    (if (i32.ne (call_indirect (type $unary) (i32.const 7) (i32.const 1)) (i32.const 21))
      (then (return (i32.const 11))))

    ;; Verify br_table
    (block $out
      (block $c1
        (block $c0
          (br_table $c0 $c1 $out (i32.const 1)))
        (return (i32.const 12)))
      (local.set $v (i32.const 99)))
    (if (i32.ne (local.get $v) (i32.const 99))
      (then (return (i32.const 13))))

    ;; Verify i64 mul, div_u, shr_s, store/load
    (local.set $w (i64.div_u (i64.mul (global.get $acc64) (i64.const 3)) (i64.const 5)))
    (i64.store (i32.const 320) (local.get $w))
    (if (i64.ne (i64.load (i32.const 320)) (i64.const 6000000000))
      (then (return (i32.const 14))))

    ;; Verify memory.fill and memory.copy
    (memory.fill (i32.const 400) (i32.const 0x5A) (i32.const 12))
    (memory.copy (i32.const 420) (i32.const 400) (i32.const 12))
    (if (i32.ne (i32.load (i32.const 428)) (i32.const 0x5A5A5A5A))
      (then (return (i32.const 15))))

    (i32.const 0))

  ;; Packed TiaFrame lives at linear address 0x0400 (1024 bytes)
  (func (export "a26_tia_ptr") (result i32)
    (i32.const 1024))

  (func (export "a26_boot")
    (local $err i32)
    (memory.fill (i32.const 1024) (i32.const 0) (i32.const 1024))
    (local.set $err (call $self_check))
    (if (i32.eqz (local.get $err))
      (then
        ;; Self-check passed! Set COLUBK ($0F0) = 0x86 (blue), COLUP0 ($0F2) = 0x1E (yellow), P0_X ($0F7) = 60
        (i32.store8 (i32.const 1264) (i32.const 0x86))
        (i32.store8 (i32.const 1266) (i32.const 0x1E))
        (i32.store8 (i32.const 1271) (i32.const 60))
        ;; Fill GRP0 lines 40..48 ($100 + 40 = 1024 + 256 + 40 = 1320) with 0xFF
        (memory.fill (i32.const 1320) (i32.const 0xFF) (i32.const 8)))
      (else
        ;; Self-check failed: set COLUBK = 0x44 (red)
        (i32.store8 (i32.const 1264) (i32.const 0x44)))))

  (func (export "a26_step") (param $inputs i32) (result i32)
    (local $x i32)
    (global.set $ticks (i32.add (global.get $ticks) (i32.const 1)))
    (local.set $x (i32.load8_u (i32.const 1271)))
    ;; RIGHT is bit 3 (8), LEFT is bit 2 (4), FIRE is bit 4 (16)
    (if (i32.and (local.get $inputs) (i32.const 8))
      (then (local.set $x (i32.add (local.get $x) (i32.const 5)))))
    (if (i32.and (local.get $inputs) (i32.const 4))
      (then (local.set $x (i32.sub (local.get $x) (i32.const 5)))))
    (i32.store8 (i32.const 1271) (local.get $x))
    ;; Sound channel 0 ($0FC..$0FE = 1276..1278) when FIRE pressed
    (if (i32.and (local.get $inputs) (i32.const 16))
      (then
        (i32.store8 (i32.const 1276) (i32.const 4))
        (i32.store8 (i32.const 1277) (i32.const 10))
        (i32.store8 (i32.const 1278) (i32.const 13)))
      (else
        (i32.store8 (i32.const 1278) (i32.const 0))))
    (global.get $ticks))
)
"#;

#[test]
fn wasm_aot_compiles_to_6507_a26_rom_passes_self_check_and_moves_tia_player() {
    let wasm = wat::parse_str(WAT_PROGRAM).unwrap();
    let rom = compile_wasm_to_a26(&wasm).unwrap();
    assert!(rom.len() >= 8192 && rom.len().is_multiple_of(2048));

    let mut console = Console::new(&rom).unwrap();
    // Run 262-scanline NTSC frames until `a26_boot` and initial `a26_step` publish front buffer.
    let mut last = console.run_frame(0).unwrap();
    for _ in 0..140 {
        last = console.run_frame(0).unwrap();
        assert_eq!(last.scanlines, 262);
        if last.colubk != 0 && last.p0_active_lines > 0 {
            break;
        }
    }

    // Background at (0, 0) must be blue (0x86), proving all 15 Wasm i32/i64/memory/call_indirect checks passed!
    assert_eq!(
        last.rgba[0..3],
        tia_to_rgb(0x86),
        "Wasm self_check passed on 6507"
    );
    // Player 0 at (62, 44) must be yellow (0x1E) via PosObject + HMOVE!
    let px = |buf: &[u8], x: usize, y: usize| -> [u8; 3] {
        let i = (y * 160 + x) * 4;
        [buf[i], buf[i + 1], buf[i + 2]]
    };
    assert_eq!(px(&last.rgba, 62, 44), tia_to_rgb(0x1E));
    assert_eq!(last.p0_x, 60);

    // Hold RIGHT + FIRE across several frames -> Player 0 moves right and TIA audio channel 0 turns on!
    for _ in 0..30 {
        last = console.run_frame(keys::RIGHT | keys::FIRE).unwrap();
        assert_eq!(last.scanlines, 262);
        if last.p0_x > 60 && last.audio[0].audv == 13 {
            break;
        }
    }
    assert!(
        last.p0_x > 60,
        "expected p0_x > 60 after holding RIGHT, got {}",
        last.p0_x
    );
    assert_eq!(last.audio[0].audc, 4);
    assert_eq!(last.audio[0].audv, 13);
}
