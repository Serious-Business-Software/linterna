//! TDD tests for Wasm-to-65C816 AOT lowering, LoROM header checksums, DMA, SPC700 IPL boot, and CPU semantics.

use build_snes::emulator::SnesEmulator;
use build_snes::{LoRomHeader, Region, compile_wasm_to_snes_rom};

const WAT_HARNESS: &str = r#"
(module
  (type $unary (func (param i32) (result i32)))
  (memory (export "memory") 2)
  (global $counter (mut i32) (i32.const 100))
  (table 2 funcref)
  (elem (i32.const 0) $double $triple)

  ;; Data segment at offset 0x0100 (DMA block base for snes_ppu_ptr)
  ;; Initializes CGRAM[0] = 0x1234, CGRAM[1] = 0x5678
  (data (i32.const 256) "\34\12\78\56")

  (func $double (type $unary) (param $x i32) (result i32)
    (i32.mul (local.get $x) (i32.const 2)))

  (func $triple (type $unary) (param $x i32) (result i32)
    (i32.mul (local.get $x) (i32.const 3)))

  (func $fib_iter (param $n i32) (result i32)
    (local $a i32)
    (local $b i32)
    (local $tmp i32)
    (local.set $a (i32.const 0))
    (local.set $b (i32.const 1))
    (block $done
      (loop $again
        (br_if $done (i32.le_s (local.get $n) (i32.const 0)))
        (local.set $tmp (i32.add (local.get $a) (local.get $b)))
        (local.set $a (local.get $b))
        (local.set $b (local.get $tmp))
        (local.set $n (i32.sub (local.get $n) (i32.const 1)))
        (br $again)))
    (local.get $a))

  (func (export "snes_ppu_ptr") (result i32)
    (i32.const 256))

  (func (export "snes_boot")
    ;; Verify 32-bit, 64-bit, division, shifts, clz/ctz/popcnt, call_indirect, br_table, bulk memory, and cross-bank WRAM!
    (local $acc i32)
    (local $acc64 i64)

    ;; 1. fib(10) == 55
    (local.set $acc (call $fib_iter (i32.const 10)))

    ;; 2. call_indirect $triple(7) == 21 -> acc = 76
    (local.set $acc
      (i32.add
        (local.get $acc)
        (call_indirect (type $unary) (i32.const 7) (i32.const 1))))

    ;; 3. Signed division & remainder: (-100 / 7) == -14, (-100 % 7) == -2 -> (-14 - -2) == -12 -> acc = 64
    (local.set $acc
      (i32.add
        (local.get $acc)
        (i32.sub
          (i32.div_s (i32.const -100) (i32.const 7))
          (i32.rem_s (i32.const -100) (i32.const 7)))))

    ;; 4. Bitwise shifts/rotates & bit counts: clz(0x00100000)=11, ctz(0x80)=7, popcnt(0xF0F)=8 -> +26 -> acc = 90
    (local.set $acc
      (i32.add
        (local.get $acc)
        (i32.add
          (i32.clz (i32.const 0x00100000))
          (i32.add
            (i32.ctz (i32.const 0x80))
            (i32.popcnt (i32.const 0x0F0F))))))

    ;; 5. 64-bit multiply + shift right: ((0x1_0000_0000 * 5) >> 32) == 5 -> acc = 95
    (local.set $acc64
      (i64.shr_u
        (i64.mul (i64.const 4294967296) (i64.const 5))
        (i64.const 32)))
    (local.set $acc (i32.add (local.get $acc) (i32.wrap_i64 (local.get $acc64))))

    ;; 6. Cross-bank WRAM write & read across $7E:FFFF -> $7F:0000 (Wasm offset 0xDFFe spans $7E:FFFE..$7F:0001!)
    (i32.store (i32.const 0xDFFE) (i32.const 0x13572468))
    (if (i32.eq (i32.load (i32.const 0xDFFE)) (i32.const 0x13572468))
      (then
        (local.set $acc (i32.add (local.get $acc) (i32.const 5)))))
    ;; acc should now equal 100!

    ;; 7. Write acc (100) as BGR555 word into CGRAM[2] (offset 256 + 4 = 260) so PPU CGRAM[2] proves execution!
    (i32.store16 (i32.const 260) (local.get $acc))

    ;; Mark dirty_flags = 1 at 256 + 0x3C28 = 15656
    (i32.store16 (i32.const 15656) (i32.const 1)))

  (func (export "snes_step") (param $pad1 i32) (param $pad2 i32) (result i32)
    ;; Increment global counter and store low 15 bits + pad1 bit check into CGRAM[3] (offset 262)
    (global.set $counter (i32.add (global.get $counter) (i32.const 1)))
    (i32.store16
      (i32.const 262)
      (i32.and
        (i32.add (global.get $counter) (i32.and (local.get $pad1) (i32.const 0x0080)))
        (i32.const 0x7FFF)))
    ;; Queue an SPC700 command when A (0x0080) is pressed!
    (if (i32.ne (i32.and (local.get $pad1) (i32.const 0x0080)) (i32.const 0))
      (then
        ;; spc_count = 1 at 256 + 0x3C2E = 15662
        (i32.store8 (i32.const 15662) (i32.const 1))
        ;; spc_cmds[0] = [seq=7, 0x80 (voice 0 square), pitch=64, vol=100] at 256 + 0x3C30 = 15664
        (i32.store8 (i32.const 15664) (i32.const 7))
        (i32.store8 (i32.const 15665) (i32.const 0x80))
        (i32.store8 (i32.const 15666) (i32.const 64))
        (i32.store8 (i32.const 15667) (i32.const 100))))
    (i32.store16 (i32.const 15656) (i32.const 1))
    (i32.const 1))
)
"#;

#[test]
fn wasm_aot_compiles_wat_into_valid_lorom_and_executes_on_65c816_ppu_dma_spc700() {
    let wasm = wat::parse_str(WAT_HARNESS).expect("valid WAT test module");
    let rom = compile_wasm_to_snes_rom(&wasm, "WAT TEST", Region::NorthAmerica, 3)
        .expect("AOT compilation to 65C816 LoROM succeeds");

    // 1. Validate LoROM power-of-two size >= 256 KB and exact 64-byte internal header at 0x7FB0..0x7FFF.
    assert!(rom.len() >= 256 * 1024 && rom.len().is_power_of_two());
    let header = LoRomHeader::read(&rom).expect("valid LoROM header");
    assert_eq!(&header.title, b"WAT TEST             ");
    assert_eq!(header.map_mode, 0x30);
    assert_eq!(header.cartridge_type, 0x02);
    assert_eq!(header.sram_size_code, 0x09);
    assert_eq!(header.country_code, 0x01);
    assert_eq!(header.developer_id, 0x33);
    assert_eq!(header.mask_rom_version, 3);
    assert_eq!(header.checksum ^ header.complement, 0xFFFF);
    let actual_sum = rom
        .iter()
        .map(|&b| u16::from(b))
        .fold(0u16, u16::wrapping_add);
    assert_eq!(header.checksum, actual_sum, "exact 16-bit ROM byte sum");

    // 2. Boot ROM cold from $00:FFFC in emulation mode!
    let mut emu = SnesEmulator::new(rom);
    assert!(
        emu.cpu().emulation_mode(),
        "65C816 starts in 6502 emulation mode"
    );
    emu.boot().expect("boot routine completes cleanly");

    assert!(
        !emu.cpu().emulation_mode(),
        "transitioned to 65C816 16-bit native mode"
    );
    assert!(
        emu.apu().driver_running(),
        "SPC700 IPL boot uploaded and started audio driver"
    );
    assert_eq!(
        emu.ppu().bg_mode(),
        0x09,
        "configured Mode 1 with BG3 priority"
    );
    assert_eq!(
        emu.ppu().inidisp(),
        0x0F,
        "forced blank released to full brightness"
    );

    // Verify `snes_boot` computed 100 and initial forced-blank DMA uploaded CGRAM[0..3]!
    assert_eq!(emu.ppu().cgram_word(0), 0x1234);
    assert_eq!(emu.ppu().cgram_word(1), 0x5678);
    assert_eq!(
        emu.ppu().cgram_word(2),
        100,
        "65C816 executed fib + call_indirect + i32.div_s + clz/ctz/popcnt + i64.mul + cross-bank WRAM"
    );

    // 3. Step 2 VBlank frames: Frame 1 idle, Frame 2 pressing SNES A button (0x0080)!
    emu.step_frame(0, 0).unwrap();
    emu.step_frame(0x0080, 0).unwrap();
    // Frame 3 NMI transfers Frame 2's results into PPU & SPC700, whose driver then needs a moment.
    emu.step_frame(0, 0).unwrap();
    emu.step_frame(0, 0).unwrap();

    assert!(
        emu.ppu().cgram_word(3) >= 102,
        "VBlank NMI + main loop stepped snes_step across frames"
    );
    assert!(
        !emu.apu().commands_played().is_empty(),
        "NMI ISR transmitted SPC700 audio command over $2140..$2143 and keyed on S-DSP voice"
    );
}
