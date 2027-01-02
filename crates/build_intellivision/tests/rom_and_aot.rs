//! Intellicart `.rom` CRC-16 container tests and Wasm-to-CP1610 AOT compiler tests.

use build_intellivision::aot::compile_wasm_to_rom;
use build_intellivision::emu::Emulator;
use build_intellivision::rom::{RomImage, RomSegment, crc16_icart};

#[test]
fn intellicart_rom_round_trips_and_detects_header_or_segment_crc_corruption() {
    let seg_a = RomSegment {
        start_addr: 0x5000,
        words: (0..2048u16).map(|i| i.wrapping_mul(3)).collect(),
    };
    let seg_b = RomSegment {
        start_addr: 0xA000,
        words: (0..100u16).map(|i| 0x0100 + i).collect(),
    };
    let rom = RomImage::from_segments(vec![seg_a, seg_b], &[(0x8100, 0x9EFF)]).unwrap();
    let bytes = rom.encode_icart();

    assert_eq!(bytes[0], 0xA8, "Intellicart magic byte");
    assert_eq!(bytes[1], 2, "two 2K-word segments");
    assert_eq!(bytes[1] ^ bytes[2], 0xFF, "segment count complement");
    assert!(crc16_icart(b"123456789") != 0);

    let decoded = RomImage::decode_icart(&bytes).unwrap();
    assert_eq!(decoded.segments().len(), 2);
    assert_eq!(decoded.segments()[0].start_addr, 0x5000);
    assert_eq!(decoded.segments()[1].start_addr, 0xA000);
    assert_eq!(decoded.segments()[1].words[0], 0x0100);
    assert!(decoded.is_writable_16bit(0x8100));
    assert!(decoded.is_writable_16bit(0x9EFF));
    assert!(!decoded.is_writable_16bit(0x5000));

    // Corrupting an enable-table byte must fail header CRC-16 verification.
    let mut bad_header = bytes.clone();
    bad_header[10] ^= 0x01;
    assert!(RomImage::decode_icart(&bad_header).is_err());

    // Corrupting a payload byte must fail segment CRC-16 verification.
    let mut bad_payload = bytes.clone();
    let last = bad_payload.len() - 5;
    bad_payload[last] ^= 0x80;
    assert!(RomImage::decode_icart(&bad_payload).is_err());

    let (bin, cfg) = rom.encode_bin_and_cfg();
    assert_eq!(bin.len(), 2 * 2048 * 2);
    assert!(cfg.contains("[mapping]"));
    assert!(cfg.contains("$5000"));
    assert!(cfg.contains("$A000"));
    assert!(cfg.contains("RAM 16"));
}

#[test]
fn wasm_aot_compiles_i32_i64_control_flow_memory_and_indirect_calls_to_cp1610() {
    let wat_src = r#"
        (module
            (memory (export "memory") 1)
            (global $g (mut i32) (i32.const 100))
            (table 2 funcref)
            (elem (i32.const 0) $add_ten $mul_three)

            (func $add_ten (param $x i32) (result i32)
                local.get $x
                i32.const 10
                i32.add)

            (func $mul_three (param $x i32) (result i32)
                local.get $x
                i32.const 3
                i32.mul)

            (type $unary (func (param i32) (result i32)))

            (func $fib_and_mem (param $n i32) (result i32)
                (local $a i32) (local $b i32) (local $i i32) (local $tmp i32) (local $big i64)
                (local.set $a (i32.const 0))
                (local.set $b (i32.const 1))
                (local.set $i (i32.const 0))
                (block $done
                    (loop $again
                        (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
                        (local.set $tmp (i32.add (local.get $a) (local.get $b)))
                        (local.set $a (local.get $b))
                        (local.set $b (local.get $tmp))
                        (local.set $i (i32.add (local.get $i) (i32.const 1)))
                        (br $again)
                    )
                )
                ;; Exercise i64 fixed-point Q16.16 style multiply + shift ((a * 0x30000) >> 16 == a * 3)
                (local.set $big
                    (i64.shr_s
                        (i64.mul
                            (i64.extend_i32_s (local.get $a))
                            (i64.const 196608))
                        (i64.const 16)))
                ;; Exercise unaligned byte/16-bit/32-bit linear memory stores and loads + call_indirect
                (i32.store (i32.const 512) (i32.wrap_i64 (local.get $big)))
                (i32.store8 (i32.const 517) (i32.const 0x5A))
                (call_indirect (type $unary) (i32.load (i32.const 512)) (i32.const 0))
                (i32.add (i32.load8_u (i32.const 517)))
            )

            ;; Hardware STIC buffer at Wasm address 1024 (797 u16 words = 1594 bytes)
            (func (export "intv_boot")
                (global.set $g (call $fib_and_mem (i32.const 7)))
                ;; Write MOB 0 X register ($0000) at word 0 of SticFrame (offset 1024)
                (i32.store16 (i32.const 1024) (i32.add (i32.const 0x0200) (global.get $g)))
            )

            (func (export "intv_step") (param $controllers i32) (result i32)
                ;; Advance MOB 0 X by 1 when Player 1 presses East (active bit 0x02 -> port bit clear)
                (if (i32.and (local.get $controllers) (i32.const 0x02))
                    (then
                        (global.set $g (i32.add (global.get $g) (i32.const 2)))
                        (i32.store16 (i32.const 1024) (i32.add (i32.const 0x0200) (global.get $g)))
                    )
                )
                (i32.const 1024)
            )

            (func (export "intv_stic_ptr") (result i32)
                (i32.const 1024)
            )
        )
    "#;

    let wasm = wat::parse_str(wat_src).unwrap();
    let rom = compile_wasm_to_rom(&wasm, "AOT TEST", 2026).unwrap();
    let mut emu = Emulator::from_rom_bytes(&rom.encode_icart()).unwrap();

    // fib(7): a=13 -> *3 = 39 -> +10 = 49 -> +0x5A (90) = 139 (0x8B) -> MOB 0 X = 0x028B!
    emu.step_frame();
    emu.step_frame();
    assert!(emu.display_enabled());
    assert_eq!(emu.stic_reg(0x0000), 0x028B);

    // Hold Disc East on Player 1 ($01FF active-low: !(0x02) = 0xFD) for 2 frames -> X increases!
    emu.set_controller_port(0, !0x02);
    emu.step_frame();
    emu.step_frame();
    assert!(emu.stic_reg(0x0000) > 0x028B);
}
