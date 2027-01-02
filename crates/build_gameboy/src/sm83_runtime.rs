//! Sharp SM83 Bank-0 hardware boot kernel, VBlank DMA/PPU/APU sync, and WebAssembly runtime helpers.

use crate::sm83_asm::{Cond, Label, Reg8, Reg16, Sm83Asm, StackReg16};
use anyhow::Result;
use gameboy::apu::{TRIGGER_NOISE, TRIGGER_PULSE1, TRIGGER_PULSE2, TRIGGER_WAVE};
use gameboy::ppu::{ABI_OFFSET_APU, ABI_OFFSET_BG_MAP, ABI_OFFSET_OAM, ABI_OFFSET_TILES};

// HRAM (`0xFF00 + offset`) allocations
pub const HR_DMA: u8 = 0x80; // 10-byte OAM DMA routine (`0xFF80..0xFF89`)
pub const HR_WLP: u8 = 0x8E; // u16 Wasm Locals Top Pointer
pub const HR_WSP: u8 = 0x90; // u16 Wasm Operand Value Stack Pointer
pub const HR_WFP: u8 = 0x92; // u16 Wasm Current Local Frame Pointer
pub const HR_WSB: u8 = 0x94; // u16 Wasm Current Function Operand Stack Base
pub const HR_BANK: u8 = 0x96; // u16 Current MBC5 ROM Bank mapped at 0x4000..0x7FFF
pub const HR_A: u8 = 0x98; // 8-byte 64-bit register A (`0xFF98..0xFF9F`)
pub const HR_B: u8 = 0xA0; // 8-byte 64-bit register B (`0xFFA0..0xFFA7`)
pub const HR_Q: u8 = 0xA8; // 8-byte 64-bit quotient/product (`0xFFA8..0xFFAF`)
pub const HR_R: u8 = 0xB0; // 8-byte 64-bit remainder (`0xFFB0..0xFFB7`)
pub const HR_SIGN_Q: u8 = 0xB8;
pub const HR_SIGN_R: u8 = 0xB9;
pub const HR_CNT: u8 = 0xBA;
pub const HR_MEM_OP: u8 = 0xBB;
pub const HR_ADDR: u8 = 0xBC; // 4-byte 32-bit effective linear memory address (`0xFFBC..0xFFBF`)
pub const HR_VBLANK: u8 = 0xC0;
pub const HR_BUTTONS: u8 = 0xC1;
pub const HR_TILES_GEN: u8 = 0xC2;
pub const HR_BG_GEN: u8 = 0xC3;
pub const HR_TMP0: u8 = 0xC4;
pub const HR_TMP1: u8 = 0xC5;

// Internal WRAM (`0xC000..0xDFFF`) layout
pub const WRAM_OAM_SHADOW: u16 = 0xC000; // 160 bytes (`0xC000..0xC09F`)
pub const WRAM_TEST_RESULT: u16 = 0xC0A0; // 8 bytes (`0xC0A0..0xC0A7`)
pub const WRAM_MEM_PAGES: u16 = 0xC0A8; // u8 current Wasm 64 KiB page count
pub const WRAM_ABI_PTR: u16 = 0xC0AC; // u32 linear memory pointer returned by `gb_step`
pub const WRAM_GLOBALS_BASE: u16 = 0xC0C0; // 64 x 8-byte Wasm globals (`0xC0C0..0xC2BF`)
pub const WRAM_VALUE_STACK_BASE: u16 = 0xC2C0; // Operand stack (`0xC2C0..0xC7FF`)
pub const WRAM_LOCALS_STACK_BASE: u16 = 0xC800; // Call-frame locals (`0xC800..0xD8FF`)
pub const WRAM_HW_SP_TOP: u16 = 0xE000; // Native SM83 stack grows down from `0xE000`

// Bank 1 (`0x4000..0x7FFF`) directory layout
pub const BANK1_FUNC_DIR_ADDR: u16 = 0x4000; // Up to 2048 x 4-byte `(bank_u16, addr_u16)` = 8 KiB
pub const BANK1_TABLE_DIR_ADDR: u16 = 0x6000; // Up to 2048 x 2-byte `func_id_u16` = 4 KiB
pub const BANK1_DATA_DIR_ADDR: u16 = 0x7000; // `count_u16`, then 10-byte records `(ram_u32, bank_u16, addr_u16, len_u16)`

/// Parameterless Wasm operator IDs dispatched via 2-byte `RST 28h; db op_id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VmOp {
    Drop = 0,
    Select = 1,
    MemorySize = 2,
    MemoryGrow = 3,
    MemoryCopy = 4,
    MemoryFill = 5,

    I32Eqz = 6,
    I32Eq = 7,
    I32Ne = 8,
    I32LtS = 9,
    I32LtU = 10,
    I32GtS = 11,
    I32GtU = 12,
    I32LeS = 13,
    I32LeU = 14,
    I32GeS = 15,
    I32GeU = 16,

    I64Eqz = 17,
    I64Eq = 18,
    I64Ne = 19,
    I64LtS = 20,
    I64LtU = 21,
    I64GtS = 22,
    I64GtU = 23,
    I64LeS = 24,
    I64LeU = 25,
    I64GeS = 26,
    I64GeU = 27,

    I32Clz = 28,
    I32Ctz = 29,
    I32Popcnt = 30,
    I32Add = 31,
    I32Sub = 32,
    I32Mul = 33,
    I32DivS = 34,
    I32DivU = 35,
    I32RemS = 36,
    I32RemU = 37,
    I32And = 38,
    I32Or = 39,
    I32Xor = 40,
    I32Shl = 41,
    I32ShrS = 42,
    I32ShrU = 43,
    I32Rotl = 44,
    I32Rotr = 45,

    I64Clz = 46,
    I64Ctz = 47,
    I64Popcnt = 48,
    I64Add = 49,
    I64Sub = 50,
    I64Mul = 51,
    I64DivS = 52,
    I64DivU = 53,
    I64RemS = 54,
    I64RemU = 55,
    I64And = 56,
    I64Or = 57,
    I64Xor = 58,
    I64Shl = 59,
    I64ShrS = 60,
    I64ShrU = 61,
    I64Rotl = 62,
    I64Rotr = 63,

    I32WrapI64 = 64,
    I64ExtendI32S = 65,
    I64ExtendI32U = 66,
    I32Extend8S = 67,
    I32Extend16S = 68,
    I64Extend8S = 69,
    I64Extend16S = 70,
    I64Extend32S = 71,
    Trap = 72,
}

pub const VM_OP_COUNT: usize = 73;

/// Memory load/store operator IDs dispatched via 6-byte `RST 30h; db mem_op; dd offset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MemOp {
    I32Load = 0,
    I64Load = 1,
    I32Load8S = 2,
    I32Load8U = 3,
    I32Load16S = 4,
    I32Load16U = 5,
    I64Load8S = 6,
    I64Load8U = 7,
    I64Load16S = 8,
    I64Load16U = 9,
    I64Load32S = 10,
    I64Load32U = 11,
    I32Store = 12,
    I64Store = 13,
    I32Store8 = 14,
    I32Store16 = 15,
    I64Store8 = 16,
    I64Store16 = 17,
    I64Store32 = 18,
}

/// Fixed Bank-0 entry addresses that compiled functions in Banks `2..N` call directly.
#[derive(Clone, Copy, Debug)]
pub struct Bank0Symbols {
    pub enter_frame: u16,
    pub leave_frame_0: u16,
    pub leave_frame_1: u16,
    pub unwind_0: u16,
    pub unwind_1: u16,
    pub far_jump: u16,
    /// Goes on at the start of the next ROM bank, with every register and flag as it was.
    pub next_bank: u16,
    pub push_const32: u16,
    pub push_const64: u16,
    pub global_get: u16,
    pub global_set: u16,
    pub call_indirect: u16,
    pub pop_cond_z: u16,
    pub pop_u32_to_de_hl: u16,
    pub done_pc: u16,
}

/// Boot behavior for Bank 0.
#[derive(Clone, Debug)]
pub enum BootMode {
    /// Full Game Boy cartridge kernel: runs `start_fn` (if any), `boot_fn`, and 60 Hz VBlank game loop calling `step_fn`.
    GameLoop {
        start_fn: Option<u16>,
        boot_fn: Option<u16>,
        step_fn: u16,
    },
    /// Headless differential test kernel: calls `func_id(arg)` once, writes `u32` return to `WRAM_TEST_RESULT`, and stops at `done_pc`.
    SingleTestCall {
        start_fn: Option<u16>,
        func_id: u16,
        arg: u32,
    },
}

/// Initial values for Wasm globals (`(global_index, initial_u64)`).
pub struct RuntimeInit<'a> {
    pub initial_pages: u8,
    /// What memory may grow to, in pages of 64 KiB.
    pub max_pages: u8,
    pub globals: &'a [(u16, u64)],
    pub mode: BootMode,
}

/// Assembles Bank 0 (`0x0000..0x3FFF`) and returns `(bank0_bytes, Bank0Symbols)`.
pub fn build_bank0(init: &RuntimeInit<'_>) -> Result<(Vec<u8>, Bank0Symbols)> {
    let mut a = Sm83Asm::new(0x0000);

    let lbl_rst_local_get = a.label();
    let lbl_rst_local_set = a.label();
    let lbl_rst_local_tee = a.label();
    let lbl_rst_far_call = a.label();
    let lbl_rst_vm_op = a.label();
    let lbl_rst_mem_op = a.label();

    // 0x0000: RST 00h -> Trap
    let lbl_trap = a.label();
    a.jp_label(lbl_trap);
    a.pad_to(0x0008);
    a.jp_label(lbl_rst_local_get);
    a.pad_to(0x0010);
    a.jp_label(lbl_rst_local_set);
    a.pad_to(0x0018);
    a.jp_label(lbl_rst_local_tee);
    a.pad_to(0x0020);
    a.jp_label(lbl_rst_far_call);
    a.pad_to(0x0028);
    a.jp_label(lbl_rst_vm_op);
    a.pad_to(0x0030);
    a.jp_label(lbl_rst_mem_op);

    // 0x0040: VBlank Interrupt Service Routine vector (3 bytes -> jumps to body)
    let lbl_vblank_isr = a.label();
    a.pad_to(0x0040);
    a.jp_label(lbl_vblank_isr);

    // 0x0048..0x0060: Other interrupt stubs -> RETI
    for vec_addr in [0x0048u16, 0x0050, 0x0058, 0x0060] {
        a.pad_to(vec_addr);
        a.reti();
    }

    // Reserve 0x0100..0x0150 for Nintendo Cartridge Header
    a.pad_to(0x0150);

    // Forward labels for core helpers
    let lbl_enter_frame = a.label();
    let lbl_leave_frame_0 = a.label();
    let lbl_leave_frame_1 = a.label();
    let lbl_unwind_0 = a.label();
    let lbl_unwind_1 = a.label();
    let lbl_far_jump = a.label();
    let lbl_next_bank = a.label();
    let lbl_far_ret = a.label();
    let lbl_push_const32 = a.label();
    let lbl_push_const64 = a.label();
    let lbl_global_get = a.label();
    let lbl_global_set = a.label();
    let lbl_call_indirect = a.label();
    let lbl_pop_cond_z = a.label();
    let lbl_pop_u32_to_de_hl = a.label();
    let lbl_push_hr_a = a.label();
    let lbl_push_hr_a_u32 = a.label();
    let lbl_pop_hr_a = a.label();
    let lbl_pop_hr_b = a.label();
    let lbl_pop_ba = a.label();
    let lbl_init_data_segments = a.label();
    let lbl_sync_vram_and_apu = a.label();
    let lbl_read_joypad = a.label();
    let lbl_done = a.label();

    // -------------------------------------------------------------------------
    // 0x0150: Hardware Boot Sequence
    // -------------------------------------------------------------------------
    a.di();
    a.ld_rr_imm16(Reg16::SP, WRAM_HW_SP_TOP);

    // Wait for VBlank (`LY >= 144`) if LCD is currently active, then turn LCD off (`LCDC = 0`)
    // BEFORE initializing SRAM, copying data segments, and running `gb_boot()` + initial `gb_step(0)`!
    a.ldh_a_imm8(0x40);
    a.bit_u3_r(7, Reg8::A);
    let boot_lcd_off = a.label();
    a.jr_cc(Cond::Z, boot_lcd_off);
    let boot_wait_vb = a.label();
    a.bind(boot_wait_vb);
    a.ldh_a_imm8(0x44);
    a.cp_a_imm8(144);
    a.jr_cc(Cond::C, boot_wait_vb);
    a.xor_a_r(Reg8::A);
    a.ldh_imm8_a(0x40);
    a.bind(boot_lcd_off);

    // Enable MBC5 External RAM (`0x0A` -> `0x0000`)
    a.ld_a_imm8(0x0A);
    a.ld_mem16_a(0x0000);
    a.xor_a_r(Reg8::A);
    a.ld_mem16_a(0x4000); // RAM bank 0
    a.ld_a_imm8(1);
    a.ld_mem16_a(0x2000); // ROM bank 1
    a.ldh_imm8_a(HR_BANK);
    a.xor_a_r(Reg8::A);
    a.ld_mem16_a(0x3000);
    a.ldh_imm8_a(HR_BANK + 1);

    // Clear WRAM 0xC000..0xC2BF (OAM shadow + kernel state + globals)
    a.ld_rr_imm16(Reg16::HL, 0xC000);
    a.ld_rr_imm16(Reg16::BC, 0x02C0);
    let clr_wram = a.label();
    a.bind(clr_wram);
    a.xor_a_r(Reg8::A);
    a.ld_hli_a();
    a.dec_rr(Reg16::BC);
    a.ld_r_r(Reg8::A, Reg8::B);
    a.or_a_r(Reg8::C);
    a.jr_cc(Cond::NZ, clr_wram);

    // Copy 10-byte OAM DMA routine into HRAM 0xFF80..0xFF89:
    // 3E C0 (LD A, 0xC0), E0 46 (LDH (0x46), A), 3E 28 (LD A, 40), 3D (DEC A), 20 FD (JR NZ, -3), C9 (RET)
    let oam_dma_code: [u8; 10] = [0x3E, 0xC0, 0xE0, 0x46, 0x3E, 0x28, 0x3D, 0x20, 0xFD, 0xC9];
    for (idx, &byte) in oam_dma_code.iter().enumerate() {
        a.ld_a_imm8(byte);
        a.ldh_imm8_a(HR_DMA + (idx as u8));
    }

    // Initialize Wasm VM pointers in HRAM
    emit_store_hr_u16(&mut a, HR_WSP, WRAM_VALUE_STACK_BASE);
    emit_store_hr_u16(&mut a, HR_WSB, WRAM_VALUE_STACK_BASE);
    emit_store_hr_u16(&mut a, HR_WLP, WRAM_LOCALS_STACK_BASE);
    emit_store_hr_u16(&mut a, HR_WFP, WRAM_LOCALS_STACK_BASE);
    a.xor_a_r(Reg8::A);
    a.ldh_imm8_a(HR_VBLANK);
    a.ldh_imm8_a(HR_BUTTONS);
    a.ldh_imm8_a(HR_TILES_GEN);
    a.ldh_imm8_a(HR_BG_GEN);

    // Store initial linear memory page count
    a.ld_a_imm8(init.initial_pages);
    a.ld_mem16_a(WRAM_MEM_PAGES);

    // Clear every page that the game has or may grow into: WebAssembly memory starts as zeros, and the battery has
    // kept what was there.
    let sram_banks_to_clear = init.max_pages * 8;
    a.ld_r_imm8(Reg8::D, 0);
    let clr_sram_bank = a.label();
    a.bind(clr_sram_bank);
    a.ld_r_r(Reg8::A, Reg8::D);
    a.ld_mem16_a(0x4000);
    a.ld_rr_imm16(Reg16::HL, 0xA000);
    a.ld_rr_imm16(Reg16::BC, 0x2000);
    let clr_sram_byte = a.label();
    a.bind(clr_sram_byte);
    a.xor_a_r(Reg8::A);
    a.ld_hli_a();
    a.dec_rr(Reg16::BC);
    a.ld_r_r(Reg8::A, Reg8::B);
    a.or_a_r(Reg8::C);
    a.jr_cc(Cond::NZ, clr_sram_byte);
    a.inc_r(Reg8::D);
    a.ld_r_r(Reg8::A, Reg8::D);
    a.cp_a_imm8(sram_banks_to_clear);
    a.jr_cc(Cond::C, clr_sram_bank);

    // Copy active Wasm data segments from ROM into MBC5 SRAM
    a.call_label(lbl_init_data_segments);

    // Initialize non-zero Wasm globals in WRAM
    for &(g_idx, val) in init.globals {
        if val != 0 && g_idx < 64 {
            let base = WRAM_GLOBALS_BASE + g_idx * 8;
            a.ld_rr_imm16(Reg16::HL, base);
            for byte in val.to_le_bytes() {
                a.ld_a_imm8(byte);
                a.ld_hli_a();
            }
        }
    }

    match init.mode {
        BootMode::SingleTestCall {
            start_fn,
            func_id,
            arg,
        } => {
            if let Some(sfn) = start_fn {
                a.rst(0x20);
                a.emit_u16(sfn);
            }
            // Push `arg` (`i32`), call `func_id`, pop `u32` return value into `WRAM_TEST_RESULT`
            a.call_label(lbl_push_const32);
            a.emit_u32(arg);
            a.rst(0x20);
            a.emit_u16(func_id);
            a.call_label(lbl_pop_hr_a);
            a.ld_rr_imm16(Reg16::HL, WRAM_TEST_RESULT);
            for i in 0..4u8 {
                a.ldh_a_imm8(HR_A + i);
                a.ld_hli_a();
            }
            a.bind(lbl_done);
            let spin = a.label();
            a.bind(spin);
            a.jr(spin);
        }
        BootMode::GameLoop {
            start_fn,
            boot_fn,
            step_fn,
        } => {
            // Enable DMG Master Sound (`NR52 = 0x80`, `NR50 = 0x77`, `NR51 = 0xFF`) and load triangle wave RAM
            a.ld_a_imm8(0x80);
            a.ldh_imm8_a(0x26);
            a.ld_a_imm8(0x77);
            a.ldh_imm8_a(0x24);
            a.ld_a_imm8(0xFF);
            a.ldh_imm8_a(0x25);
            let tri_wave: [u8; 16] = [
                0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF, 0xFE, 0xDC, 0xBA, 0x98, 0x76, 0x54,
                0x32, 0x10,
            ];
            for (i, &wb) in tri_wave.iter().enumerate() {
                a.ld_a_imm8(wb);
                a.ldh_imm8_a(0x30 + (i as u8));
            }

            if let Some(sfn) = start_fn {
                a.rst(0x20);
                a.emit_u16(sfn);
            }
            if let Some(bfn) = boot_fn {
                a.rst(0x20);
                a.emit_u16(bfn);
            }

            // Run initial `gb_step(0)` while LCD is off so initial 256 VRAM tiles, BG map, and OAM are loaded cleanly!
            a.call_label(lbl_push_const32);
            a.emit_u32(0);
            a.rst(0x20);
            a.emit_u16(step_fn);
            a.call_label(lbl_pop_hr_a);
            a.ld_rr_imm16(Reg16::HL, WRAM_ABI_PTR);
            for i in 0..4u8 {
                a.ldh_a_imm8(HR_A + i);
                a.ld_hli_a();
            }
            a.call_label(lbl_sync_vram_and_apu);
            a.call_imm16(0xFF00 | u16::from(HR_DMA));

            // Turn LCD on (`LCDC = 0x93`), clear pending `IF`, enable VBlank interrupt (`IE = 0x01`), `EI`
            a.ld_a_imm8(0x93);
            a.ldh_imm8_a(0x40);
            a.xor_a_r(Reg8::A);
            a.ldh_imm8_a(0x0F);
            a.ld_a_imm8(0x01);
            a.ldh_imm8_a(0xFF);
            a.ei();

            // 60 Hz Main Frame Loop:
            // 1. Read joypad -> push u32 buttons -> call `step_fn` -> store `WRAM_ABI_PTR`
            // 2. Stage 160-byte OAM into `WRAM_OAM_SHADOW`
            // 3. Wait for VBlank ISR (`HALT` until `HR_VBLANK != 0` — ISR immediately DMAs OAM!)
            // 4. Flush BG map, palettes, scroll, and APU registers during VBlank!
            let frame_loop = a.label();
            a.bind(frame_loop);
            // Standard `LD B, B` (0x40) hardware no-op marker right after each VBlank sync completes
            // and immediately before sampling `P1`/`JOYP` for the next simulation frame.
            a.ld_r_r(Reg8::B, Reg8::B);
            a.call_label(lbl_read_joypad);
            // Push 32-bit zero-extended `HR_BUTTONS` onto Wasm operand stack
            a.xor_a_r(Reg8::A);
            for i in 1..8u8 {
                a.ldh_imm8_a(HR_A + i);
            }
            a.ldh_a_imm8(HR_BUTTONS);
            a.ldh_imm8_a(HR_A);
            a.call_label(lbl_push_hr_a);

            a.rst(0x20);
            a.emit_u16(step_fn);
            a.call_label(lbl_pop_hr_a);
            a.ld_rr_imm16(Reg16::HL, WRAM_ABI_PTR);
            for i in 0..4u8 {
                a.ldh_a_imm8(HR_A + i);
                a.ld_hli_a();
            }

            // Stage OAM shadow buffer before VBlank so VBlank ISR's OAM DMA transfers the fresh frame!
            emit_copy_abi_oam_to_shadow(&mut a);

            // Wait for VBlank interrupt
            a.xor_a_r(Reg8::A);
            a.ldh_imm8_a(HR_VBLANK);
            let wait_vblank_irq = a.label();
            a.bind(wait_vblank_irq);
            a.halt();
            a.ldh_a_imm8(HR_VBLANK);
            a.or_a_r(Reg8::A);
            a.jr_cc(Cond::Z, wait_vblank_irq);

            // Inside VBlank: sync palettes/scroll, BG map, any new dynamic tiles, and APU channels!
            a.call_label(lbl_sync_vram_and_apu);
            a.jp_label(frame_loop);

            a.bind(lbl_done);
            a.ret();
        }
    }

    // Trap routine (`unreachable` / division by zero)
    a.bind(lbl_trap);
    a.di();
    let trap_spin = a.label();
    a.bind(trap_spin);
    a.halt();
    a.jr(trap_spin);

    // VBlank ISR body
    a.bind(lbl_vblank_isr);
    a.push(StackReg16::AF);
    a.call_imm16(0xFF00 | u16::from(HR_DMA));
    a.ld_a_imm8(1);
    a.ldh_imm8_a(HR_VBLANK);
    a.pop(StackReg16::AF);
    a.reti();

    // -------------------------------------------------------------------------
    // Joypad Scanner (`0xFF00` -> `HR_BUTTONS` matching `gameboy::keys`)
    // -------------------------------------------------------------------------
    a.bind(lbl_read_joypad);
    // Select D-pad (P14=0, P15=1 -> write 0x20): active-low bits 0..3 = Right, Left, Up, Down
    a.ld_a_imm8(0x20);
    a.ldh_imm8_a(0x00);
    a.ldh_a_imm8(0x00);
    a.ldh_a_imm8(0x00);
    a.cpl();
    a.and_a_imm8(0x0F);
    a.ld_r_r(Reg8::B, Reg8::A);
    // Select Buttons (P14=1, P15=0 -> write 0x10): active-low bits 0..3 = A, B, Select, Start
    a.ld_a_imm8(0x10);
    a.ldh_imm8_a(0x00);
    a.ldh_a_imm8(0x00);
    a.ldh_a_imm8(0x00);
    a.cpl();
    a.and_a_imm8(0x0F);
    a.rlca();
    a.rlca();
    a.rlca();
    a.rlca();
    a.or_a_r(Reg8::B);
    a.ldh_imm8_a(HR_BUTTONS);
    // Deselect both lines (`0x30`)
    a.ld_a_imm8(0x30);
    a.ldh_imm8_a(0x00);
    a.ret();

    // -------------------------------------------------------------------------
    // Active Data Segments Initializer (reads Bank 1 `BANK1_DATA_DIR_ADDR`)
    // -------------------------------------------------------------------------
    a.bind(lbl_init_data_segments);
    // Switch temporarily to Bank 1
    a.ld_a_imm8(1);
    a.ld_mem16_a(0x2000);
    a.xor_a_r(Reg8::A);
    a.ld_mem16_a(0x3000);
    a.ld_rr_imm16(Reg16::HL, BANK1_DATA_DIR_ADDR);
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A); // BC = chunk count
    let data_chunk_loop = a.label();
    let data_chunks_done = a.label();
    a.bind(data_chunk_loop);
    a.ld_r_r(Reg8::A, Reg8::B);
    a.or_a_r(Reg8::C);
    a.jp_cc_label(Cond::Z, data_chunks_done);
    a.dec_rr(Reg16::BC);
    a.push(StackReg16::BC);

    // Ensure Bank 1 mapped to read 10-byte chunk descriptor at HL
    a.ld_a_imm8(1);
    a.ld_mem16_a(0x2000);
    a.xor_a_r(Reg8::A);
    a.ld_mem16_a(0x3000);
    for i in 0..4u8 {
        a.ld_a_hli();
        a.ldh_imm8_a(HR_ADDR + i);
    }
    // src_bank (u16) -> HR_A[0..2], src_addr (u16) -> DE, len (u16) -> BC
    a.ld_a_hli();
    a.ldh_imm8_a(HR_A);
    a.ld_a_hli();
    a.ldh_imm8_a(HR_A + 1);
    a.ld_a_hli();
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::D, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A);
    a.push(StackReg16::HL); // save next descriptor ptr

    // Map `src_bank` into 0x4000..0x7FFF and single target SRAM bank into 0xA000..0xBFFF
    // (wasm_aot splits data chunks so no chunk ever crosses an 8 KiB SRAM bank boundary!)
    a.ldh_a_imm8(HR_A);
    a.ld_mem16_a(0x2000);
    a.ldh_a_imm8(HR_A + 1);
    a.ld_mem16_a(0x3000);

    a.ldh_a_imm8(HR_ADDR + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
    for _ in 0..5 {
        a.srl_r(Reg8::A);
    }
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(HR_ADDR + 2);
    a.and_a_imm8(0x07);
    a.rlca();
    a.rlca();
    a.rlca();
    a.or_a_r(Reg8::L);
    a.ld_mem16_a(0x4000);

    a.ld_r_r(Reg8::A, Reg8::H);
    a.and_a_imm8(0x1F);
    a.or_a_imm8(0xA0);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_a_imm8(HR_ADDR);
    a.ld_r_r(Reg8::L, Reg8::A);

    let copy_byte_loop = a.label();
    let copy_bytes_done = a.label();
    a.bind(copy_byte_loop);
    a.ld_r_r(Reg8::A, Reg8::B);
    a.or_a_r(Reg8::C);
    a.jr_cc(Cond::Z, copy_bytes_done);
    a.ld_a_ind_de();
    a.ld_hli_a();
    a.inc_rr(Reg16::DE);
    a.dec_rr(Reg16::BC);
    a.jr(copy_byte_loop);

    a.bind(copy_bytes_done);
    a.pop(StackReg16::HL);
    a.pop(StackReg16::BC);
    a.jp_label(data_chunk_loop);

    a.bind(data_chunks_done);
    // Restore `HR_BANK`
    a.ldh_a_imm8(HR_BANK);
    a.ld_mem16_a(0x2000);
    a.ldh_a_imm8(HR_BANK + 1);
    a.ld_mem16_a(0x3000);
    a.ret();

    // -------------------------------------------------------------------------
    // VBlank VRAM + Palette + APU Synchronizer (reads `ABI_BYTES` at `WRAM_ABI_PTR`)
    // -------------------------------------------------------------------------
    let lbl_sram_read_byte = a.label();
    a.bind(lbl_sync_vram_and_apu);
    // Copy OAM too in case this is the boot frame
    emit_copy_abi_oam_to_shadow(&mut a);

    // Read header bytes 4..16 from `WRAM_ABI_PTR + 4` into `HR_B[0..8]` and `HR_Q[0..4]`
    emit_load_abi_addr_plus(&mut a, 4);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_B));
    a.ld_r_imm8(Reg8::B, 12);
    let hdr_loop = a.label();
    a.bind(hdr_loop);
    a.push(StackReg16::BC);
    a.push(StackReg16::HL);
    a.call_label(lbl_sram_read_byte);
    a.ld_r_r(Reg8::E, Reg8::A);
    emit_inc_hr_u32(&mut a, HR_ADDR);
    a.pop(StackReg16::HL);
    a.pop(StackReg16::BC);
    a.ld_r_r(Reg8::A, Reg8::E);
    a.ld_hli_a();
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, hdr_loop);

    // Apply BGP (HR_B+1 -> 0xFF47), OBP0 (+2 -> 0xFF48), OBP1 (+3 -> 0xFF49), SCX (+4 -> 0xFF43), SCY (+5 -> 0xFF42), WX (+6 -> 0xFF4B), WY (+7 -> 0xFF4A)
    for (src_off, io_reg) in [
        (1u8, 0x47u8),
        (2, 0x48),
        (3, 0x49),
        (4, 0x43),
        (5, 0x42),
        (6, 0x4B),
        (7, 0x4A),
    ] {
        a.ldh_a_imm8(HR_B + src_off);
        a.ldh_imm8_a(io_reg);
    }

    // Check if `tiles_generation` (`HR_Q + 3`, header byte 15) changed -> upload `tile_count * 16` bytes to VRAM `0x8000`
    a.ldh_a_imm8(HR_TILES_GEN);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_Q + 3);
    a.cp_a_r(Reg8::B);
    let skip_tiles = a.label();
    a.jp_cc_label(Cond::Z, skip_tiles);
    a.ldh_imm8_a(HR_TILES_GEN);
    // Byte count = `tile_count * 16` (`HR_Q[0..2] << 4`)
    a.ldh_a_imm8(HR_Q);
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ldh_a_imm8(HR_Q + 1);
    a.ld_r_r(Reg8::B, Reg8::A);
    for _ in 0..4 {
        a.sla_r(Reg8::C);
        a.rl_r(Reg8::B);
    }
    emit_load_abi_addr_plus(&mut a, ABI_OFFSET_TILES as u16);
    a.ld_rr_imm16(Reg16::DE, 0x8000);
    emit_copy_sram_to_de(&mut a, lbl_sram_read_byte);
    a.bind(skip_tiles);

    // Check if `bg_generation` (`HR_Q + 2`, header byte 14) changed -> upload first 18 rows (18 * 32 = 576 bytes) to VRAM `0x9800`
    a.ldh_a_imm8(HR_BG_GEN);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_Q + 2);
    a.cp_a_r(Reg8::B);
    let skip_bg = a.label();
    a.jp_cc_label(Cond::Z, skip_bg);
    a.ldh_imm8_a(HR_BG_GEN);
    emit_load_abi_addr_plus(&mut a, ABI_OFFSET_BG_MAP as u16);
    a.ld_rr_imm16(Reg16::BC, 18 * 32);
    a.ld_rr_imm16(Reg16::DE, 0x9800);
    emit_copy_sram_to_de(&mut a, lbl_sram_read_byte);
    a.bind(skip_bg);

    // Read 19 APU bytes from `WRAM_ABI_PTR + ABI_OFFSET_APU` into `HR_A[0..8]`, `HR_B[0..8]`, `HR_Q[0..3]`
    emit_load_abi_addr_plus(&mut a, ABI_OFFSET_APU as u16);
    a.ld_rr_imm16(Reg16::HL, 0xFF00 | u16::from(HR_A));
    a.ld_r_imm8(Reg8::B, 19);
    let apu_rd = a.label();
    a.bind(apu_rd);
    a.push(StackReg16::BC);
    a.push(StackReg16::HL);
    a.call_label(lbl_sram_read_byte);
    a.ld_r_r(Reg8::E, Reg8::A);
    emit_inc_hr_u32(&mut a, HR_ADDR);
    a.pop(StackReg16::HL);
    a.pop(StackReg16::BC);
    a.ld_r_r(Reg8::A, Reg8::E);
    a.ld_hli_a();
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, apu_rd);

    // `HR_A[0]` = `triggered` mask
    // Pulse 1: `HR_A[1..=5]` -> `0xFF10..=0xFF14`
    a.ldh_a_imm8(HR_A);
    a.and_a_imm8(TRIGGER_PULSE1);
    let skip_p1 = a.label();
    a.jr_cc(Cond::Z, skip_p1);
    for i in 0..5u8 {
        a.ldh_a_imm8(HR_A + 1 + i);
        a.ldh_imm8_a(0x10 + i);
    }
    a.bind(skip_p1);

    // Pulse 2: `HR_A[6..=7], HR_B[0..=1]` -> `0xFF16..=0xFF19`
    a.ldh_a_imm8(HR_A);
    a.and_a_imm8(TRIGGER_PULSE2);
    let skip_p2 = a.label();
    a.jr_cc(Cond::Z, skip_p2);
    for (src, dst) in [
        (HR_A + 6, 0x16u8),
        (HR_A + 7, 0x17),
        (HR_B, 0x18),
        (HR_B + 1, 0x19),
    ] {
        a.ldh_a_imm8(src);
        a.ldh_imm8_a(dst);
    }
    a.bind(skip_p2);

    // Wave: `HR_B[2..=6]` -> `0xFF1A..=0xFF1E`
    a.ldh_a_imm8(HR_A);
    a.and_a_imm8(TRIGGER_WAVE);
    let skip_wave = a.label();
    a.jr_cc(Cond::Z, skip_wave);
    for i in 0..5u8 {
        a.ldh_a_imm8(HR_B + 2 + i);
        a.ldh_imm8_a(0x1A + i);
    }
    a.bind(skip_wave);

    // Noise: `HR_B[7], HR_Q[0..=2]` -> `0xFF20..=0xFF23`
    a.ldh_a_imm8(HR_A);
    a.and_a_imm8(TRIGGER_NOISE);
    let skip_noise = a.label();
    a.jr_cc(Cond::Z, skip_noise);
    for (src, dst) in [
        (HR_B + 7, 0x20u8),
        (HR_Q, 0x21),
        (HR_Q + 1, 0x22),
        (HR_Q + 2, 0x23),
    ] {
        a.ldh_a_imm8(src);
        a.ldh_imm8_a(dst);
    }
    a.bind(skip_noise);
    a.ret();

    // -------------------------------------------------------------------------
    // Core Stack & Frame Primitives
    // -------------------------------------------------------------------------

    // `sram_read_byte`: reads 1 byte from linear memory at `HR_ADDR` (`0x00000..0x1FFFF`) into `A`
    a.bind(lbl_sram_read_byte);
    // bank = ((HR_ADDR+1) >> 5) | ((HR_ADDR+2) << 3)
    a.ldh_a_imm8(HR_ADDR + 1);
    a.ld_r_r(Reg8::D, Reg8::A);
    for _ in 0..5 {
        a.srl_r(Reg8::A);
    }
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ldh_a_imm8(HR_ADDR + 2);
    a.and_a_imm8(0x07);
    a.rlca();
    a.rlca();
    a.rlca();
    a.or_a_r(Reg8::E);
    a.ld_mem16_a(0x4000);
    // ptr = 0xA000 | ((D & 0x1F) << 8) | HR_ADDR[0]
    a.ld_r_r(Reg8::A, Reg8::D);
    a.and_a_imm8(0x1F);
    a.or_a_imm8(0xA0);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_a_imm8(HR_ADDR);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ld_r_ind_hl(Reg8::A);
    a.ret();

    // `push_hr_a`: pushes 8 bytes of `HR_A` onto `[WSP]` and advances `WSP += 8`
    a.bind(lbl_push_hr_a);
    emit_load_hr_u16_to_hl(&mut a, HR_WSP);
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_A));
    a.ld_r_imm8(Reg8::B, 8);
    let push_lp = a.label();
    a.bind(push_lp);
    a.ld_a_ind_de();
    a.ld_hli_a();
    a.inc_rr(Reg16::DE);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, push_lp);
    emit_store_hl_to_hr_u16(&mut a, HR_WSP);
    a.ret();

    // `push_hr_a_u32`: zeroes `HR_A[4..8]`, then `JP push_hr_a`
    a.bind(lbl_push_hr_a_u32);
    a.xor_a_r(Reg8::A);
    for i in 4..8u8 {
        a.ldh_imm8_a(HR_A + i);
    }
    a.jp_label(lbl_push_hr_a);

    // `pop_hr_a`: `WSP -= 8`, copies 8 bytes `[WSP]` -> `HR_A`
    a.bind(lbl_pop_hr_a);
    emit_sub_hr_u16_by_8_to_hl(&mut a, HR_WSP);
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_A));
    a.ld_r_imm8(Reg8::B, 8);
    let pop_a_lp = a.label();
    a.bind(pop_a_lp);
    a.ld_a_hli();
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, pop_a_lp);
    a.ret();

    // `pop_hr_b`: `WSP -= 8`, copies 8 bytes `[WSP]` -> `HR_B`
    a.bind(lbl_pop_hr_b);
    emit_sub_hr_u16_by_8_to_hl(&mut a, HR_WSP);
    a.ld_rr_imm16(Reg16::DE, 0xFF00 | u16::from(HR_B));
    a.ld_r_imm8(Reg8::B, 8);
    let pop_b_lp = a.label();
    a.bind(pop_b_lp);
    a.ld_a_hli();
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, pop_b_lp);
    a.ret();

    // `pop_ba`: pops RHS (top) into `HR_B`, then LHS (second) into `HR_A`
    a.bind(lbl_pop_ba);
    a.call_label(lbl_pop_hr_b);
    a.jp_label(lbl_pop_hr_a);

    // `pop_cond_z`: pops `i32` condition into `HR_A`, sets SM83 `Z` flag iff `cond == 0`
    a.bind(lbl_pop_cond_z);
    a.call_label(lbl_pop_hr_a);
    a.ldh_a_imm8(HR_A);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_A + 1);
    a.or_a_r(Reg8::B);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_A + 2);
    a.or_a_r(Reg8::B);
    a.ld_r_r(Reg8::B, Reg8::A);
    a.ldh_a_imm8(HR_A + 3);
    a.or_a_r(Reg8::B);
    a.ret();

    // `pop_u32_to_de_hl`: pops `u32` into `DE:HL` (`HL` = low 16 bits, `DE` = high 16 bits)
    a.bind(lbl_pop_u32_to_de_hl);
    a.call_label(lbl_pop_hr_a);
    a.ldh_a_imm8(HR_A);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(HR_A + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_a_imm8(HR_A + 2);
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ldh_a_imm8(HR_A + 3);
    a.ld_r_r(Reg8::D, Reg8::A);
    a.ret();

    // `push_const32`: reads inline `u32` at `(SP)` (sign-extended? No, `i32` ops only read low 4 bytes; zero-extend upper 4 bytes), advances return PC by 4
    a.bind(lbl_push_const32);
    a.pop(StackReg16::HL);
    for i in 0..4u8 {
        a.ld_a_hli();
        a.ldh_imm8_a(HR_A + i);
    }
    a.xor_a_r(Reg8::A);
    for i in 4..8u8 {
        a.ldh_imm8_a(HR_A + i);
    }
    a.push(StackReg16::HL);
    a.jp_label(lbl_push_hr_a);

    // `push_const64`: reads inline `u64` at `(SP)`, advances return PC by 8
    a.bind(lbl_push_const64);
    a.pop(StackReg16::HL);
    for i in 0..8u8 {
        a.ld_a_hli();
        a.ldh_imm8_a(HR_A + i);
    }
    a.push(StackReg16::HL);
    a.jp_label(lbl_push_hr_a);

    // `RST 08h` (`local.get`): inline `u16` byte offset `idx * 8`
    a.bind(lbl_rst_local_get);
    a.pop(StackReg16::HL);
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A);
    a.push(StackReg16::HL);
    emit_load_hr_u16_to_hl(&mut a, HR_WFP);
    a.add_hl_rr(Reg16::BC);
    for i in 0..8u8 {
        a.ld_a_hli();
        a.ldh_imm8_a(HR_A + i);
    }
    a.jp_label(lbl_push_hr_a);

    // `RST 10h` (`local.set`): inline `u16` byte offset `idx * 8`
    a.bind(lbl_rst_local_set);
    a.pop(StackReg16::HL);
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A);
    a.push(StackReg16::HL);
    a.push(StackReg16::BC);
    a.call_label(lbl_pop_hr_a);
    a.pop(StackReg16::BC);
    emit_load_hr_u16_to_hl(&mut a, HR_WFP);
    a.add_hl_rr(Reg16::BC);
    for i in 0..8u8 {
        a.ldh_a_imm8(HR_A + i);
        a.ld_hli_a();
    }
    a.ret();

    // `RST 18h` (`local.tee`): inline `u16` byte offset `idx * 8`
    a.bind(lbl_rst_local_tee);
    a.pop(StackReg16::HL);
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A);
    a.push(StackReg16::HL);
    // Peek top 8 bytes at `WSP - 8` into `HR_A` without popping
    a.push(StackReg16::BC);
    emit_load_hr_u16_to_hl(&mut a, HR_WSP);
    for _ in 0..8 {
        a.dec_rr(Reg16::HL);
    }
    for i in 0..8u8 {
        a.ld_a_hli();
        a.ldh_imm8_a(HR_A + i);
    }
    a.pop(StackReg16::BC);
    emit_load_hr_u16_to_hl(&mut a, HR_WFP);
    a.add_hl_rr(Reg16::BC);
    for i in 0..8u8 {
        a.ldh_a_imm8(HR_A + i);
        a.ld_hli_a();
    }
    a.ret();

    // `global_get`: inline `u16` byte offset `idx * 8`
    a.bind(lbl_global_get);
    a.pop(StackReg16::HL);
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A);
    a.push(StackReg16::HL);
    a.ld_rr_imm16(Reg16::HL, WRAM_GLOBALS_BASE);
    a.add_hl_rr(Reg16::BC);
    for i in 0..8u8 {
        a.ld_a_hli();
        a.ldh_imm8_a(HR_A + i);
    }
    a.jp_label(lbl_push_hr_a);

    // `global_set`: inline `u16` byte offset `idx * 8`
    a.bind(lbl_global_set);
    a.pop(StackReg16::HL);
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A);
    a.push(StackReg16::HL);
    a.push(StackReg16::BC);
    a.call_label(lbl_pop_hr_a);
    a.pop(StackReg16::BC);
    a.ld_rr_imm16(Reg16::HL, WRAM_GLOBALS_BASE);
    a.add_hl_rr(Reg16::BC);
    for i in 0..8u8 {
        a.ldh_a_imm8(HR_A + i);
        a.ld_hli_a();
    }
    a.ret();

    // -------------------------------------------------------------------------
    // Cross-Bank Call (`RST 20h`), `call_indirect`, `far_jump`, Frame Enter/Leave/Unwind
    // -------------------------------------------------------------------------
    let lbl_dispatch_func_bc = a.label();

    // `RST 20h`: inline `u16` `func_id`
    a.bind(lbl_rst_far_call);
    a.pop(StackReg16::HL);
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A);
    // `HL` is caller's return PC, `BC` is `func_id`
    a.jp_label(lbl_dispatch_func_bc);

    // `call_indirect`: pops `u32` table index from operand stack, looks up `func_id` in Bank 1 `BANK1_TABLE_DIR_ADDR`
    a.bind(lbl_call_indirect);
    a.call_label(lbl_pop_hr_a);
    a.pop(StackReg16::HL); // caller's return PC
    a.push(StackReg16::HL);
    // Map Bank 1 temporarily to read `func_id` at `0x6000 + table_idx * 2`
    a.ld_a_imm8(1);
    a.ld_mem16_a(0x2000);
    a.xor_a_r(Reg8::A);
    a.ld_mem16_a(0x3000);
    a.ldh_a_imm8(HR_A);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(HR_A + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.add_hl_rr(Reg16::HL); // * 2
    a.ld_rr_imm16(Reg16::DE, BANK1_TABLE_DIR_ADDR);
    a.add_hl_rr(Reg16::DE);
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A);
    // Check `0xFFFF` uninitialized slot -> trap!
    a.ld_r_r(Reg8::A, Reg8::B);
    a.and_a_r(Reg8::C);
    a.cp_a_imm8(0xFF);
    a.jp_cc_label(Cond::Z, lbl_trap);
    a.pop(StackReg16::HL); // caller's return PC
    // Fall through to `lbl_dispatch_func_bc`

    // `lbl_dispatch_func_bc`: `HL` = caller return PC, `BC` = `func_id`
    a.bind(lbl_dispatch_func_bc);
    // Save caller return PC, `HR_BANK`, `HR_WFP`, `HR_WLP`, `HR_WSB` on SM83 hardware stack!
    a.push(StackReg16::HL);
    for hr_ptr in [HR_BANK, HR_WFP, HR_WLP, HR_WSB] {
        a.ldh_a_imm8(hr_ptr);
        a.ld_r_r(Reg8::E, Reg8::A);
        a.ldh_a_imm8(hr_ptr + 1);
        a.ld_r_r(Reg8::D, Reg8::A);
        a.push(StackReg16::DE);
    }
    // Look up `(callee_bank, callee_addr)` at `BANK1_FUNC_DIR_ADDR + func_id * 4` in Bank 1
    a.ld_a_imm8(1);
    a.ld_mem16_a(0x2000);
    a.xor_a_r(Reg8::A);
    a.ld_mem16_a(0x3000);
    a.ld_r_r(Reg8::L, Reg8::C);
    a.ld_r_r(Reg8::H, Reg8::B);
    a.add_hl_rr(Reg16::HL);
    a.add_hl_rr(Reg16::HL); // * 4
    a.ld_rr_imm16(Reg16::DE, BANK1_FUNC_DIR_ADDR);
    a.add_hl_rr(Reg16::DE);
    a.ld_a_hli();
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::D, Reg8::A); // DE = callee_bank
    a.ld_a_hli();
    a.ld_r_r(Reg8::C, Reg8::A);
    a.ld_a_hli();
    a.ld_r_r(Reg8::B, Reg8::A); // BC = callee_addr

    // Switch MBC5 ROM bank to `DE` (`callee_bank`)
    a.ld_r_r(Reg8::A, Reg8::E);
    a.ld_mem16_a(0x2000);
    a.ldh_imm8_a(HR_BANK);
    a.ld_r_r(Reg8::A, Reg8::D);
    a.ld_mem16_a(0x3000);
    a.ldh_imm8_a(HR_BANK + 1);

    // Push `lbl_far_ret` onto `SP` and jump to `BC` (`callee_addr`)!
    a.ld_rr_label(Reg16::HL, lbl_far_ret);
    a.push(StackReg16::HL);
    a.ld_r_r(Reg8::L, Reg8::C);
    a.ld_r_r(Reg8::H, Reg8::B);
    a.jp_hl();

    // `lbl_far_ret`: restores `HR_WSB`, `HR_WLP`, `HR_WFP`, `HR_BANK` + MBC5 bank, then `RET`s to caller!
    a.bind(lbl_far_ret);
    for hr_ptr in [HR_WSB, HR_WLP, HR_WFP, HR_BANK] {
        a.pop(StackReg16::DE);
        a.ld_r_r(Reg8::A, Reg8::E);
        a.ldh_imm8_a(hr_ptr);
        a.ld_r_r(Reg8::A, Reg8::D);
        a.ldh_imm8_a(hr_ptr + 1);
    }
    a.ldh_a_imm8(HR_BANK);
    a.ld_mem16_a(0x2000);
    a.ldh_a_imm8(HR_BANK + 1);
    a.ld_mem16_a(0x3000);
    a.ret();

    // `far_jump`: `BC` = target_bank, `HL` = target_addr -> switches MBC5 ROM bank and jumps to `HL`!
    a.bind(lbl_far_jump);
    a.ld_r_r(Reg8::A, Reg8::C);
    a.ld_mem16_a(0x2000);
    a.ldh_imm8_a(HR_BANK);
    a.ld_r_r(Reg8::A, Reg8::B);
    a.ld_mem16_a(0x3000);
    a.ldh_imm8_a(HR_BANK + 1);
    a.jp_hl();

    // `next_bank`: code that fills a bank jumps here, from between any two instructions, so nothing may change.
    a.bind(lbl_next_bank);
    a.push(StackReg16::AF);
    a.ldh_a_imm8(HR_BANK);
    a.add_a_imm8(1);
    a.ldh_imm8_a(HR_BANK);
    a.ld_mem16_a(0x2000);
    a.ldh_a_imm8(HR_BANK + 1);
    a.adc_a_imm8(0);
    a.ldh_imm8_a(HR_BANK + 1);
    a.ld_mem16_a(0x3000);
    a.pop(StackReg16::AF);
    a.jp_imm16(0x4000);

    // Emit frame prologue/epilogue/unwind and all 73 `VmOp` + 19 `MemOp` handlers
    let core_labels = crate::sm83_ops::CoreLabels {
        trap: lbl_trap,
        sram_read_byte: lbl_sram_read_byte,
        push_hr_a: lbl_push_hr_a,
        push_hr_a_u32: lbl_push_hr_a_u32,
        pop_hr_a: lbl_pop_hr_a,
        pop_hr_b: lbl_pop_hr_b,
        pop_ba: lbl_pop_ba,
        pop_cond_z: lbl_pop_cond_z,
    };
    crate::sm83_ops::emit_frame_and_vm_ops(
        &mut a,
        &core_labels,
        lbl_enter_frame,
        lbl_leave_frame_0,
        lbl_leave_frame_1,
        lbl_unwind_0,
        lbl_unwind_1,
        lbl_rst_vm_op,
        lbl_rst_mem_op,
        init.max_pages,
    );

    // Record exact Bank-0 symbol addresses before assembling
    let sym_addr =
        |asm: &Sm83Asm, lbl: Label| -> u16 { asm.label_addr(lbl).expect("bound Bank-0 label") };
    let symbols = Bank0Symbols {
        enter_frame: sym_addr(&a, lbl_enter_frame),
        leave_frame_0: sym_addr(&a, lbl_leave_frame_0),
        leave_frame_1: sym_addr(&a, lbl_leave_frame_1),
        unwind_0: sym_addr(&a, lbl_unwind_0),
        unwind_1: sym_addr(&a, lbl_unwind_1),
        far_jump: sym_addr(&a, lbl_far_jump),
        next_bank: sym_addr(&a, lbl_next_bank),
        push_const32: sym_addr(&a, lbl_push_const32),
        push_const64: sym_addr(&a, lbl_push_const64),
        global_get: sym_addr(&a, lbl_global_get),
        global_set: sym_addr(&a, lbl_global_set),
        call_indirect: sym_addr(&a, lbl_call_indirect),
        pop_cond_z: sym_addr(&a, lbl_pop_cond_z),
        pop_u32_to_de_hl: sym_addr(&a, lbl_pop_u32_to_de_hl),
        done_pc: sym_addr(&a, lbl_done),
    };
    let mut bank0 = a.finish()?;
    bank0.resize(0x4000, 0x00);
    Ok((bank0, symbols))
}

fn emit_store_hr_u16(a: &mut Sm83Asm, hr: u8, val: u16) {
    let [lo, hi] = val.to_le_bytes();
    a.ld_a_imm8(lo);
    a.ldh_imm8_a(hr);
    a.ld_a_imm8(hi);
    a.ldh_imm8_a(hr + 1);
}

fn emit_load_hr_u16_to_hl(a: &mut Sm83Asm, hr: u8) {
    a.ldh_a_imm8(hr);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_a_imm8(hr + 1);
    a.ld_r_r(Reg8::H, Reg8::A);
}

fn emit_store_hl_to_hr_u16(a: &mut Sm83Asm, hr: u8) {
    a.ld_r_r(Reg8::A, Reg8::L);
    a.ldh_imm8_a(hr);
    a.ld_r_r(Reg8::A, Reg8::H);
    a.ldh_imm8_a(hr + 1);
}

fn emit_sub_hr_u16_by_8_to_hl(a: &mut Sm83Asm, hr: u8) {
    a.ldh_a_imm8(hr);
    a.sub_a_imm8(8);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ldh_imm8_a(hr);
    a.ldh_a_imm8(hr + 1);
    a.sbc_a_imm8(0);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_imm8_a(hr + 1);
}

fn emit_inc_hr_u32(a: &mut Sm83Asm, hr: u8) {
    let done = a.label();
    for i in 0..4u8 {
        a.ldh_a_imm8(hr + i);
        a.inc_r(Reg8::A);
        a.ldh_imm8_a(hr + i);
        if i < 3 {
            a.jr_cc(Cond::NZ, done);
        }
    }
    a.bind(done);
}

fn emit_load_abi_addr_plus(a: &mut Sm83Asm, addend: u16) {
    let [lo, hi] = addend.to_le_bytes();
    a.ld_a_mem16(WRAM_ABI_PTR);
    a.add_a_imm8(lo);
    a.ldh_imm8_a(HR_ADDR);
    a.ld_a_mem16(WRAM_ABI_PTR + 1);
    a.adc_a_imm8(hi);
    a.ldh_imm8_a(HR_ADDR + 1);
    a.ld_a_mem16(WRAM_ABI_PTR + 2);
    a.adc_a_imm8(0);
    a.ldh_imm8_a(HR_ADDR + 2);
    a.ld_a_mem16(WRAM_ABI_PTR + 3);
    a.adc_a_imm8(0);
    a.ldh_imm8_a(HR_ADDR + 3);
}

fn emit_copy_abi_oam_to_shadow(a: &mut Sm83Asm) {
    emit_load_abi_addr_plus(a, ABI_OFFSET_OAM as u16);
    a.ld_rr_imm16(Reg16::DE, WRAM_OAM_SHADOW);
    a.ld_r_imm8(Reg8::B, 160);
    let lp = a.label();
    a.bind(lp);
    // Inline bank/addr read so we don't need forward label here
    a.push(StackReg16::BC);
    a.push(StackReg16::DE);
    a.ldh_a_imm8(HR_ADDR + 1);
    a.ld_r_r(Reg8::D, Reg8::A);
    for _ in 0..5 {
        a.srl_r(Reg8::A);
    }
    a.ld_r_r(Reg8::E, Reg8::A);
    a.ldh_a_imm8(HR_ADDR + 2);
    a.and_a_imm8(0x07);
    a.rlca();
    a.rlca();
    a.rlca();
    a.or_a_r(Reg8::E);
    a.ld_mem16_a(0x4000);
    a.ld_r_r(Reg8::A, Reg8::D);
    a.and_a_imm8(0x1F);
    a.or_a_imm8(0xA0);
    a.ld_r_r(Reg8::H, Reg8::A);
    a.ldh_a_imm8(HR_ADDR);
    a.ld_r_r(Reg8::L, Reg8::A);
    a.ld_r_ind_hl(Reg8::A);
    a.pop(StackReg16::DE);
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    emit_inc_hr_u32(a, HR_ADDR);
    a.pop(StackReg16::BC);
    a.dec_r(Reg8::B);
    a.jr_cc(Cond::NZ, lp);
}

fn emit_copy_sram_to_de(a: &mut Sm83Asm, lbl_sram_read_byte: Label) {
    let lp = a.label();
    let done = a.label();
    a.bind(lp);
    a.ld_r_r(Reg8::A, Reg8::B);
    a.or_a_r(Reg8::C);
    a.jr_cc(Cond::Z, done);
    a.push(StackReg16::BC);
    a.push(StackReg16::DE);
    a.call_label(lbl_sram_read_byte);
    a.ld_r_r(Reg8::L, Reg8::A);
    emit_inc_hr_u32(a, HR_ADDR);
    a.ld_r_r(Reg8::A, Reg8::L);
    a.pop(StackReg16::DE);
    a.pop(StackReg16::BC);
    a.ld_ind_de_a();
    a.inc_rr(Reg16::DE);
    a.dec_rr(Reg16::BC);
    a.jr(lp);
    a.bind(done);
}
