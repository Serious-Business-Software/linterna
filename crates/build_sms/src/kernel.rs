//! Fixed ROM Bank 0 (`0x0000..0x3FFF`) Z80 Hardware Kernel, VDP/PSG VBlank Uploader, and Wasm Runtime Intrinsics.

use crate::asm::Z80Asm;
use crate::emu::TEST_RESULT_ADDR;
use crate::emu::mapper::encode_ram_ctrl;
use crate::rom::BANK_SIZE;
use anyhow::{Result, ensure};
use sms::abi::{
    ABI_CRAM_OFFSET, ABI_FLAGS_OFFSET, ABI_NAMETABLE_OFFSET, ABI_PSG_LEN_OFFSET, ABI_PSG_OFFSET,
    ABI_SAT_XN_OFFSET, ABI_SAT_Y_OFFSET, ABI_SCROLL_X_OFFSET, ABI_SCROLL_Y_OFFSET,
    ABI_TILE_DIRTY_OFFSET, ABI_TILES_OFFSET, dirty,
};
use std::collections::BTreeMap;

// System RAM (`0xC000..0xDFF0`, keeping `0xDFF0..0xDFFF` untouched so `0xFFFC..0xFFFF` mapper mirror is pristine)
pub const VBLANK_READY: u16 = 0xC000;
pub const VDP_STATUS_LAST: u16 = 0xC001;
pub const PAUSE_NMI_LATCH: u16 = 0xC002;
pub const CUR_ROM_BANK: u16 = 0xC003;
pub const CUR_RAM_CTRL: u16 = 0xC004;
pub const SIGN_TMP: u16 = 0xC005;
pub const MEM_PAGES: u16 = 0xC006; // u16
pub const MEM_MAX_PAGES: u16 = 0xC008; // u16
pub const ABI_LINEAR_PTR: u16 = 0xC00A; // u32
pub const TMP_U16: u16 = 0xC00E; // u16
pub const CUR_RAM_BANK: u16 = 0xC037; // cached 0..31 mapped Cart RAM bank (0xFF when uninitialized)

pub const SCRATCH_A: u16 = 0xC010; // 8 bytes
pub const SCRATCH_B: u16 = 0xC018; // 8 bytes
pub const SCRATCH_Q: u16 = 0xC020; // 8 bytes
pub const SCRATCH_R: u16 = 0xC028; // 8 bytes

pub const VDP_STAGE_BUF: u16 = 0xC038; // 8 bytes temporary staging
pub const GLOBALS_BASE: u16 = 0xC040; // up to 56 x 8-byte globals (`0xC040..0xC1FF`)
pub const WASM_STACK_BASE: u16 = 0xC200; // `IX` (FP) and `IY` (SP) grow upward in `0xC200..0xD6FF`
pub const Z80_STACK_TOP: u16 = 0xDFF0; // `SP` grows downward in `0xD700..0xDFF0`

// Sega Mapper hardware registers
pub const MAPPER_RAM_CTRL: u16 = 0xFFFC;
pub const MAPPER_SLOT0: u16 = 0xFFFD;
pub const MAPPER_SLOT1: u16 = 0xFFFE;
pub const MAPPER_SLOT2: u16 = 0xFFFF;

// Bank 1 (`0x4000..0x7FEF` + `0x7FF0..0x7FFF` `"TMR SEGA"`) & Banks 2+ Function Directory addresses
pub const META_BANK: u8 = 1;
pub const FUNC_DIR_FIRST_BANK: u8 = 2;
pub const FUNC_DIR_BASE: u16 = 0x4000;
pub const FUNC_TYPES_BASE: u16 = 0x4000; // [u16; 4096] (`0x4000..0x5FFF`)
pub const INDIRECT_TABLE_BASE: u16 = 0x6000; // [u16; 2048] (`0x6000..0x6FFF`)
pub const BOOT_INIT_BASE: u16 = 0x7000;
pub const BOOT_GLOBALS_INIT: u16 = 0x7010; // 56 x 8-byte globals = 448 bytes (`0x7010..0x71CF`)
pub const BOOT_DATA_SEGS: u16 = 0x71D0; // up to 300 x 12-byte descriptors (`0x71D0..0x7FEF`, before `0x7FF0` `"TMR SEGA"`)

/// Boot behavior compiled into Bank 0.
#[derive(Clone, Debug)]
pub enum BootMode {
    /// Full Sega Master System cartridge boot + 60 Hz VBlank / VDP / PSG / 2-player controller loop.
    GameCartridge {
        start_fn: Option<u16>,
        abi_ptr_fn: u16,
        init_fn: u16,
        step_fn: u16,
        seed: u32,
    },
    /// Unit/differential test harness calling one exported Wasm function and storing the `i32` return at `TEST_RESULT_ADDR`.
    TestCall {
        start_fn: Option<u16>,
        target_fn: u16,
        args: Vec<i32>,
    },
}

/// Assembled Bank 0 (`16,384` bytes) and resolved helper entry addresses.
pub struct KernelBank0 {
    pub bytes: [u8; BANK_SIZE],
    pub labels: BTreeMap<String, u16>,
}

pub fn build_bank0(mode: &BootMode) -> Result<KernelBank0> {
    let mut a = Z80Asm::new(0x0000);

    // 0x0000: Hardware Reset Vector
    a.di();
    a.im1();
    a.ld_sp_imm(Z80_STACK_TOP);
    a.jp_label("boot");

    // 0x0038: Z80 IM 1 VDP VBlank Interrupt Handler
    a.pad_to(0x0038);
    a.label("isr_vblank");
    a.push_af();
    a.in_a(0xBF);
    a.ld_mem_a(VDP_STATUS_LAST);
    a.ld_a_imm(1);
    a.ld_mem_a(VBLANK_READY);
    a.pop_af();
    a.ei();
    a.reti();

    // 0x0066: Z80 Non-Maskable Interrupt (Console PAUSE button!)
    a.pad_to(0x0066);
    a.label("isr_pause_nmi");
    a.push_af();
    a.ld_a_imm(1);
    a.ld_mem_a(PAUSE_NMI_LATCH);
    a.pop_af();
    a.retn();

    // 32-byte lookup table mapping 5-bit Cart RAM bank (0..31) -> 0xFFFC control byte
    a.pad_to(0x0080);
    a.label("ram_ctrl_lut");
    for bank in 0..32u8 {
        a.emit_u8(encode_ram_ctrl(bank));
    }

    // VDP Mode 4 initial register values (R0..R10), display initially blanked (R1 = 0x80) until frame 0 is uploaded!
    a.label("vdp_init_regs");
    let vdp_regs: [u8; 11] = [
        0x04, // R0: Mode 4 enabled
        0x80, // R1: Display blanked during boot, 8x8 sprites
        0x0E, // R2: Name Table at 0x3800
        0xFF, // R3: all 1s for Mode 4
        0xFF, // R4: all 1s for Mode 4
        0xFF, // R5: Sprite Attribute Table at 0x3F00
        0xFB, // R6: Sprite tiles at 0x0000 (bit 2 = 0)
        0x00, // R7: Backdrop = Sprite palette index 0
        0x00, // R8: Scroll X = 0
        0x00, // R9: Scroll Y = 0
        0xFF, // R10: Line interrupt off
    ];
    a.emit(&vdp_regs);

    // --- BOOT SEQUENCE ---
    a.label("boot");
    // 1. Clear System RAM 0xC000..0xDFEF (0x1FF0 bytes) BEFORE writing mapper registers (since 0xFFFC..0xFFFF mirrors 0xDFFC..0xDFFF).
    a.ld_hl_imm(0xC000);
    a.ld_de_imm(0xC001);
    a.ld_bc_imm(0x1FEF);
    a.emit(&[0x36, 0x00]); // LD (HL), 0
    a.ldir();

    // 2. Initialize Sega Mapper registers: Slot 0 = Bank 0, Slot 1 = META_BANK (2), Slot 2 = Cart RAM Bank 0.
    a.ld_a_imm(0);
    a.ld_mem_a(MAPPER_SLOT0);
    a.ld_mem_a(MAPPER_SLOT2);
    a.ld_a_imm(META_BANK);
    a.ld_mem_a(CUR_ROM_BANK);
    a.ld_mem_a(MAPPER_SLOT1);
    a.ld_a_imm(encode_ram_ctrl(0));
    a.ld_mem_a(CUR_RAM_CTRL);
    a.ld_mem_a(MAPPER_RAM_CTRL);
    a.ld_a_imm(0);
    a.ld_mem_a(CUR_RAM_BANK);

    // 3. Read Boot Init Table from Bank 2 (`BOOT_INIT_BASE = 0x7800`):
    //    +0: initial_mem_pages (u16), +2: max_mem_pages (u16), +4: globals_count (u16)
    a.ld_hl_mem(BOOT_INIT_BASE);
    a.ld_mem_hl(MEM_PAGES);
    a.ld_hl_mem(BOOT_INIT_BASE + 2);
    a.ld_mem_hl(MEM_MAX_PAGES);

    // Clear initial Cart RAM banks (`initial_mem_pages * 4` banks, capped at 32)
    a.ld_a_mem(MEM_PAGES);
    a.emit(&[0x87, 0x87]); // ADD A, A; ADD A, A -> pages * 4 banks
    a.emit(&[0xB7]); // OR A
    a.jr_z_label("boot_ram_cleared");
    a.emit(&[0x47]); // LD B, A (count)
    a.ld_c_imm(0); // bank index
    a.label("boot_clear_bank_loop");
    a.push_bc();
    a.emit(&[0x79]); // LD A, C
    a.call_label("map_ram_bank_a");
    a.ld_hl_imm(0x8000);
    a.ld_de_imm(0x8001);
    a.ld_bc_imm(0x3FFF);
    a.emit(&[0x36, 0x00]); // LD (HL), 0
    a.ldir();
    a.pop_bc();
    a.emit(&[0x0C]); // INC C
    a.djnz_label("boot_clear_bank_loop");
    a.label("boot_ram_cleared");

    // 4. Copy initial Wasm globals (up to 56 x 8 = 448 bytes) from Bank 2 `BOOT_GLOBALS_INIT` to `GLOBALS_BASE`.
    a.ld_a_imm(META_BANK);
    a.ld_mem_a(CUR_ROM_BANK);
    a.ld_mem_a(MAPPER_SLOT1);
    a.ld_hl_imm(BOOT_GLOBALS_INIT);
    a.ld_de_imm(GLOBALS_BASE);
    a.ld_bc_imm(56 * 8);
    a.ldir();

    // 5. Unpack Active Data Segment chunks from `BOOT_DATA_SEGS` in Bank 1 (`META_BANK`):
    //    Each 12-byte descriptor is guaranteed not to cross a 16 KiB ROM bank OR 16 KiB Cart RAM bank,
    //    so every chunk copies directly from Slot 1 (`0x4000..0x7FFF`) to Slot 2 (`0x8000..0xBFFF`) via `LDIR`!
    a.ld_ix_imm(BOOT_DATA_SEGS);
    a.label("boot_data_loop");
    a.ld_a_imm(META_BANK);
    a.ld_mem_a(CUR_ROM_BANK);
    a.ld_mem_a(MAPPER_SLOT1);
    a.emit(&[0xDD, 0x4E, 0x04]); // LD C, (IX+4)
    a.emit(&[0xDD, 0x46, 0x05]); // LD B, (IX+5) ; BC = chunk_len
    a.emit(&[0x78, 0xB1]); // LD A, B; OR C
    a.jr_z_label("boot_data_done");
    a.push_bc();
    a.emit(&[0xDD, 0x7E, 0x00]); // LD A, (IX+0) -> data rom_bank
    a.ld_mem_a(TMP_U16);
    // Map destination Cart RAM bank & compute Slot 2 destination ptr in DE
    a.emit(&[0xDD, 0x6E, 0x08]); // L = dst_lin[0]
    a.emit(&[0xDD, 0x66, 0x09]); // H = dst_lin[1]
    a.emit(&[0xDD, 0x5E, 0x0A]); // E = dst_lin[2]
    a.emit(&[0xDD, 0x56, 0x0B]); // D = dst_lin[3]
    a.call_label("linear_ptr_dehl"); // maps Cart RAM bank, HL = 0x8000..(0xBFFF)
    a.ex_de_hl(); // DE = Slot 2 Cart RAM destination
    // Load ROM source address in HL and map data rom_bank into Slot 1
    a.emit(&[0xDD, 0x6E, 0x02]); // L = rom_src_addr_lo
    a.emit(&[0xDD, 0x66, 0x03]); // H = rom_src_addr_hi
    a.ld_a_mem(TMP_U16);
    a.ld_mem_a(CUR_ROM_BANK);
    a.ld_mem_a(MAPPER_SLOT1);
    a.pop_bc(); // BC = chunk_len
    a.ldir();

    a.ld_bc_imm(12);
    a.emit(&[0xDD, 0x09]); // ADD IX, BC
    a.jr_label("boot_data_loop");
    a.label("boot_data_done");

    // 6. Silence SN76489 PSG channels 0..3 and initialize Mode-4 VDP!
    for att in [0x9Fu8, 0xBF, 0xDF, 0xFF] {
        a.ld_a_imm(att);
        a.out_a(0x7F);
    }
    a.call_label("vdp_init_hardware");

    // 7. Initialize Wasm frame & operand stack pointers (`IX = 0xC200`, `IY = 0xC200`).
    a.ld_ix_imm(WASM_STACK_BASE);
    a.ld_iy_imm(WASM_STACK_BASE);

    match mode {
        BootMode::TestCall {
            start_fn,
            target_fn,
            args,
        } => {
            if let Some(sfn) = *start_fn {
                a.ld_de_imm(sfn);
                a.call_label("op_call");
            }
            for &arg in args {
                let bytes = arg.to_le_bytes();
                let lo = u16::from_le_bytes([bytes[0], bytes[1]]);
                let hi = u16::from_le_bytes([bytes[2], bytes[3]]);
                a.ld_hl_imm(lo);
                a.ld_de_imm(hi);
                a.call_label("op_push32");
            }
            a.ld_de_imm(*target_fn);
            a.call_label("op_call");
            a.call_label("op_pop32");
            a.ld_mem_hl(TEST_RESULT_ADDR + 2);
            a.ld_mem_de(TEST_RESULT_ADDR + 4);
            a.ld_a_imm(1);
            a.ld_mem_a(TEST_RESULT_ADDR);
            a.halt();
            a.jp_label("test_done_spin");
            a.label("test_done_spin");
            a.halt();
            a.jr_label("test_done_spin");
        }
        BootMode::GameCartridge {
            start_fn,
            abi_ptr_fn,
            init_fn,
            step_fn,
            seed,
        } => {
            if let Some(sfn) = *start_fn {
                a.ld_de_imm(sfn);
                a.call_label("op_call");
            }
            // Query ABI_LINEAR_PTR = sms_abi_ptr()
            a.ld_de_imm(*abi_ptr_fn);
            a.call_label("op_call");
            a.call_label("op_pop32");
            a.ld_mem_hl(ABI_LINEAR_PTR);
            a.ld_mem_de(ABI_LINEAR_PTR + 2);

            // Call sms_init(seed)
            let sb = seed.to_le_bytes();
            a.ld_hl_imm(u16::from_le_bytes([sb[0], sb[1]]));
            a.ld_de_imm(u16::from_le_bytes([sb[2], sb[3]]));
            a.call_label("op_push32");
            a.ld_de_imm(*init_fn);
            a.call_label("op_call");

            // Compute & upload initial frame 0 while display is blanked (`sms_step(0xFF, 0xFF, 0)`)
            a.ld_a_imm(0xFF);
            a.call_label("op_const_u8");
            a.ld_a_imm(0xFF);
            a.call_label("op_const_u8");
            a.call_label("op_const_zero");
            a.ld_de_imm(*step_fn);
            a.call_label("op_call");
            a.call_label("op_drop32");
            a.call_label("vdp_upload_abi");

            // Enable VDP Display + VBlank Interrupt (`R1 = 0xE0`) and clear pending VDP status!
            a.in_a(0xBF);
            a.ld_a_imm(0);
            a.ld_mem_a(VBLANK_READY);
            a.ld_a_imm(0xE0);
            a.out_a(0xBF);
            a.ld_a_imm(0x81);
            a.out_a(0xBF);
            a.ei();

            // Main 60 Hz Cartridge Loop:
            // 1. Wait for VBlank (`0x0038` ISR sets `VBLANK_READY = 1`)
            // 2. Upload queued ABI delta to Mode-4 VDP & SN76489 PSG during VBlank
            // 3. Sample `0xDC`, `0xDD`, and `PAUSE_NMI_LATCH`, and run `sms_step(dc, dd, pause)`
            a.label("main_frame_loop");
            a.ld_a_mem(VBLANK_READY);
            a.emit(&[0xB7]); // OR A
            a.jr_nz_label("vblank_arrived");
            a.ei();
            a.halt();
            a.jr_label("main_frame_loop");

            a.label("vblank_arrived");
            a.emit(&[0xAF]); // XOR A
            a.ld_mem_a(VBLANK_READY);
            a.call_label("vdp_upload_abi");

            // Poll active-low controller ports 0xDC and 0xDD + atomic read-and-clear of PAUSE_NMI_LATCH
            a.in_a(0xDC);
            a.call_label("op_const_u8");
            a.in_a(0xDD);
            a.call_label("op_const_u8");
            a.di();
            a.ld_a_mem(PAUSE_NMI_LATCH);
            a.push_af();
            a.emit(&[0xAF]); // XOR A
            a.ld_mem_a(PAUSE_NMI_LATCH);
            a.ei();
            a.pop_af();
            a.call_label("op_const_u8");

            a.ld_de_imm(*step_fn);
            a.call_label("op_call");
            a.call_label("op_drop32");
            a.jp_label("main_frame_loop");
        }
    }

    // --- VDP HARDWARE INIT & VBLANK ABI UPLOADER ---
    emit_vdp_routines(&mut a);

    // --- WASM RUNTIME INTRINSICS ---
    emit_stack_and_call_intrinsics(&mut a);
    crate::kernel_ops::emit_memory_intrinsics(&mut a);
    crate::kernel_ops::emit_i64_and_i32_intrinsics(&mut a);

    let (vec_bytes, labels) = a.finish()?;
    ensure!(
        vec_bytes.len() <= BANK_SIZE,
        "Bank 0 Z80 kernel exceeded 16 KiB ({} bytes)",
        vec_bytes.len()
    );
    let mut bytes = [0u8; BANK_SIZE];
    bytes[..vec_bytes.len()].copy_from_slice(&vec_bytes);
    Ok(KernelBank0 { bytes, labels })
}

fn emit_vdp_routines(a: &mut Z80Asm) {
    a.label("vdp_init_hardware");
    a.in_a(0xBF); // reset control port latch
    a.ld_hl_label("vdp_init_regs");
    a.ld_b_imm(11);
    a.ld_c_imm(0x80);
    a.label("vdp_reg_loop");
    a.emit(&[0x7E]); // LD A, (HL)
    a.out_a(0xBF);
    a.emit(&[0x79]); // LD A, C
    a.out_a(0xBF);
    a.emit(&[0x23, 0x0C]); // INC HL; INC C
    a.djnz_label("vdp_reg_loop");

    // Clear 16 KiB VRAM (`0x0000..0x3FFF`)
    a.ld_a_imm(0x00);
    a.out_a(0xBF);
    a.ld_a_imm(0x40);
    a.out_a(0xBF);
    a.ld_bc_imm(0x4000);
    a.label("vdp_clear_vram");
    a.emit(&[0xAF]); // XOR A
    a.out_a(0xBE);
    a.emit(&[0x0B, 0x78, 0xB1]); // DEC BC; LD A, B; OR C
    a.jr_nz_label("vdp_clear_vram");

    // Clear 32B CRAM
    a.ld_a_imm(0x00);
    a.out_a(0xBF);
    a.ld_a_imm(0xC0);
    a.out_a(0xBF);
    a.ld_b_imm(32);
    a.label("vdp_clear_cram");
    a.emit(&[0xAF]);
    a.out_a(0xBE);
    a.djnz_label("vdp_clear_cram");

    // Terminate SAT at 0x3F00 with 0xD0
    a.ld_a_imm(0x00);
    a.out_a(0xBF);
    a.ld_a_imm(0x40 | 0x3F);
    a.out_a(0xBF);
    a.ld_a_imm(0xD0);
    a.out_a(0xBE);
    a.ret();

    // Helper `abi_read_a`: given BC = offset inside ABI_BUF, returns byte in A!
    a.label("abi_addr_dehl");
    a.ld_hl_mem(ABI_LINEAR_PTR);
    a.ld_de_mem(ABI_LINEAR_PTR + 2);
    a.emit(&[0x09]); // ADD HL, BC
    a.ret_nc();
    a.emit(&[0x13]); // INC DE
    a.ret();

    a.label("abi_read_a");
    a.call_label("abi_addr_dehl");
    a.call_label("linear_ptr_dehl");
    a.emit(&[0x7E]); // LD A, (HL)
    a.ret();

    // Helper `vdp_stream_from_abi`: DE:HL = linear start addr, BC = byte count (>0) -> streams BC bytes to port 0xBE!
    a.label("vdp_stream_from_abi");
    a.push_bc();
    // Compute initial bank in D = ((E & 7) << 2) | (H >> 6), map once, HL = 0x8000 | (HL & 0x3FFF)
    a.emit(&[0x7B, 0xE6, 0x07, 0x87, 0x87, 0x57]); // D = (E & 7) << 2
    a.emit(&[0x7C, 0x07, 0x07, 0xE6, 0x03, 0xB2, 0x57]); // A = ((H>>6)&3) | D; D = A
    a.call_label("map_ram_bank_a");
    a.emit(&[0x7C, 0xE6, 0x3F, 0xF6, 0x80, 0x67]); // H = 0x80 | (H & 0x3F)
    a.pop_bc();
    a.label("vdp_stream_fast_lp");
    a.emit(&[0x7E]); // LD A, (HL)
    a.out_a(0xBE);
    a.emit(&[0x23]); // INC HL
    a.emit(&[0xCB, 0x74]); // BIT 6, H (0xC000?)
    a.jr_z_label("vdp_stream_no_wrap");
    a.emit(&[0x26, 0x80, 0x14, 0x7A]); // LD H, 0x80; INC D; LD A, D
    a.call_label("map_ram_bank_a");
    a.label("vdp_stream_no_wrap");
    a.emit(&[0x0B, 0x78, 0xB1]); // DEC BC; LD A, B; OR C
    a.jr_nz_label("vdp_stream_fast_lp");
    a.ret();

    // `vdp_upload_abi`: uploads PSG commands + dirty VDP sections from `ABI_LINEAR_PTR`
    a.label("vdp_upload_abi");
    // 1. PSG commands (`ABI_PSG_LEN_OFFSET`, `ABI_PSG_OFFSET`)
    a.ld_bc_imm(ABI_PSG_LEN_OFFSET as u16);
    a.call_label("abi_read_a");
    a.emit(&[0xB7]); // OR A
    a.jr_z_label("vdp_psg_done");
    a.emit(&[0x47]); // LD B, A
    a.ld_hl_mem(ABI_LINEAR_PTR);
    a.ld_de_mem(ABI_LINEAR_PTR + 2);
    a.push_bc();
    a.ld_bc_imm(ABI_PSG_OFFSET as u16);
    a.emit(&[0x09]); // ADD HL, BC
    a.jr_nc_label("vdp_psg_nc");
    a.emit(&[0x13]);
    a.label("vdp_psg_nc");
    a.pop_bc();
    a.label("vdp_psg_loop");
    a.push_bc();
    a.push_de();
    a.push_hl();
    a.call_label("linear_ptr_dehl");
    a.emit(&[0x7E]);
    a.out_a(0x7F);
    a.pop_hl();
    a.pop_de();
    a.emit(&[0x23, 0x7C, 0xB5]);
    a.jr_nz_label("vdp_psg_inc_ok");
    a.emit(&[0x13]);
    a.label("vdp_psg_inc_ok");
    a.pop_bc();
    a.djnz_label("vdp_psg_loop");
    a.label("vdp_psg_done");

    // Read dirty_flags into VDP_STAGE_BUF[0]
    a.ld_bc_imm(ABI_FLAGS_OFFSET as u16);
    a.call_label("abi_read_a");
    a.ld_mem_a(VDP_STAGE_BUF);

    // 2. Scroll R8 / R9 if dirty::SCROLL
    a.emit(&[0xCB, 0x67]); // BIT 4, A
    a.jr_z_label("vdp_scroll_done");
    a.ld_bc_imm(ABI_SCROLL_X_OFFSET as u16);
    a.call_label("abi_read_a");
    a.out_a(0xBF);
    a.ld_a_imm(0x88);
    a.out_a(0xBF);
    a.ld_bc_imm(ABI_SCROLL_Y_OFFSET as u16);
    a.call_label("abi_read_a");
    a.out_a(0xBF);
    a.ld_a_imm(0x89);
    a.out_a(0xBF);
    a.label("vdp_scroll_done");

    // 3. CRAM 32 bytes if dirty::CRAM
    a.ld_a_mem(VDP_STAGE_BUF);
    a.emit(&[0xCB, 0x47]); // BIT 0, A
    a.jr_z_label("vdp_cram_done");
    a.ld_a_imm(0x00);
    a.out_a(0xBF);
    a.ld_a_imm(0xC0);
    a.out_a(0xBF);
    a.ld_bc_imm(ABI_CRAM_OFFSET as u16);
    a.call_label("abi_addr_dehl");
    a.ld_bc_imm(32);
    a.call_label("vdp_stream_from_abi");
    a.label("vdp_cram_done");

    // 4. Dirty 4bpp Tiles (`0..256`) if dirty::TILES
    a.ld_a_mem(VDP_STAGE_BUF);
    a.emit(&[0xCB, 0x5F]); // BIT 3, A
    a.jr_z_label("vdp_tiles_done");
    a.ld_c_imm(0); // tile index 0..=255
    a.label("vdp_tile_check_loop");
    a.push_bc();
    // Read tile_dirty[C >> 3] and test bit (C & 7)
    a.emit(&[0x79, 0xCB, 0x3F, 0xCB, 0x3F, 0xCB, 0x3F]); // LD A, C; SRL A; SRL A; SRL A
    a.emit(&[0x4F]); // LD C, A
    a.ld_b_imm(0);
    a.ld_hl_imm(ABI_TILE_DIRTY_OFFSET as u16);
    a.emit(&[0x09]); // ADD HL, BC
    a.emit(&[0x44, 0x4D]); // LD B, H; LD C, L
    a.call_label("abi_read_a"); // A = dirty mask byte
    a.pop_bc();
    a.push_bc();
    // Shift A right by (C & 7) to put target bit into bit 0
    a.emit(&[0x47]); // LD B, A (mask byte)
    a.emit(&[0x79, 0xE6, 0x07]); // LD A, C; AND 7
    a.jr_z_label("vdp_tile_bit_ready");
    a.emit(&[0x4F, 0x78]); // LD C, A; LD A, B
    a.label("vdp_tile_shift");
    a.emit(&[0xCB, 0x3F]); // SRL A
    a.emit(&[0x0D]); // DEC C
    a.jr_nz_label("vdp_tile_shift");
    a.emit(&[0x47]); // LD B, A
    a.label("vdp_tile_bit_ready");
    a.emit(&[0x78, 0xE6, 0x01]); // LD A, B; AND 1
    a.pop_bc();
    a.jr_z_label("vdp_tile_next");
    // Upload tile C (32 bytes) to VRAM address `C * 32`!
    a.push_bc();
    a.emit(&[0x69]); // LD L, C
    a.emit(&[0x26, 0x00]); // LD H, 0
    // HL = C * 32 (5x ADD HL, HL)
    a.emit(&[0x29, 0x29, 0x29, 0x29, 0x29]);
    a.emit(&[0x7D]); // LD A, L
    a.out_a(0xBF);
    a.emit(&[0x7C, 0xF6, 0x40]); // LD A, H; OR 0x40
    a.out_a(0xBF);
    // Linear source = ABI_LINEAR_PTR + ABI_TILES_OFFSET + (C * 32)
    a.ld_bc_imm(ABI_TILES_OFFSET as u16);
    a.emit(&[0x09]); // ADD HL, BC -> HL = ABI_TILES_OFFSET + C * 32 (max 2096 + 8160 = 10256 < 65535!)
    a.emit(&[0x44, 0x4D]); // LD B, H; LD C, L
    a.call_label("abi_addr_dehl");
    a.ld_bc_imm(32);
    a.call_label("vdp_stream_from_abi");
    a.pop_bc();

    a.label("vdp_tile_next");
    a.emit(&[0x0C]); // INC C
    a.jr_nz_label("vdp_tile_check_loop");
    a.label("vdp_tiles_done");

    // 5. Name Table (`0x3800`, 1792 bytes) if dirty::NAMETABLE
    a.ld_a_mem(VDP_STAGE_BUF);
    a.emit(&[0xCB, 0x4F]); // BIT 1, A
    a.jr_z_label("vdp_nt_done");
    a.ld_a_imm(0x00);
    a.out_a(0xBF);
    a.ld_a_imm(0x40 | 0x38);
    a.out_a(0xBF);
    a.ld_bc_imm(ABI_NAMETABLE_OFFSET as u16);
    a.call_label("abi_addr_dehl");
    a.ld_bc_imm(1792);
    a.call_label("vdp_stream_from_abi");
    a.label("vdp_nt_done");

    // 6. Sprite Attribute Table (`0x3F00` 64B Y + `0x3F80` 128B XN) if dirty::SAT
    a.ld_a_mem(VDP_STAGE_BUF);
    a.emit(&[0xCB, 0x57]); // BIT 2, A
    a.ret_z();
    a.ld_a_imm(0x00);
    a.out_a(0xBF);
    a.ld_a_imm(0x40 | 0x3F);
    a.out_a(0xBF);
    a.ld_bc_imm(ABI_SAT_Y_OFFSET as u16);
    a.call_label("abi_addr_dehl");
    a.ld_bc_imm(64);
    a.call_label("vdp_stream_from_abi");

    a.ld_a_imm(0x80);
    a.out_a(0xBF);
    a.ld_a_imm(0x40 | 0x3F);
    a.out_a(0xBF);
    a.ld_bc_imm(ABI_SAT_XN_OFFSET as u16);
    a.call_label("abi_addr_dehl");
    a.ld_bc_imm(128);
    a.call_label("vdp_stream_from_abi");
    a.ret();
    let _ = (
        dirty::CRAM,
        dirty::NAMETABLE,
        dirty::SAT,
        dirty::TILES,
        dirty::SCROLL,
    );
}

fn emit_stack_and_call_intrinsics(a: &mut Z80Asm) {
    // `op_trap`: sets trap byte at TEST_RESULT_ADDR + 1 and halts safely.
    a.label("op_trap");
    a.ld_a_imm(1);
    a.ld_mem_a(TEST_RESULT_ADDR + 1);
    a.di();
    a.halt();
    a.jr_label("op_trap");

    // `op_far_jump`: A = new Slot 1 ROM bank, HL = target address in 0x4000..0x7FFF
    a.label("op_far_jump");
    a.ld_mem_a(CUR_ROM_BANK);
    a.ld_mem_a(MAPPER_SLOT1);
    a.jp_hl();

    // `op_const_zero`: push 0i32
    a.label("op_const_zero");
    a.emit(&[0xAF]); // XOR A
    a.label("op_const_u8");
    a.emit(&[0xFD, 0x77, 0x00]); // LD (IY+0), A
    a.emit(&[0xAF]);
    a.emit(&[0xFD, 0x77, 0x01]);
    a.emit(&[0xFD, 0x77, 0x02]);
    a.emit(&[0xFD, 0x77, 0x03]);
    a.ld_bc_imm(4);
    a.emit(&[0xFD, 0x09]); // ADD IY, BC
    a.ret();

    // `op_push_bool_a`: A is 0 or 1 -> push i32
    a.label("op_push_bool_a");
    a.jp_label("op_const_u8");

    // `op_push32`: DE:HL -> push [L, H, E, D]
    a.label("op_push32");
    a.emit(&[0xFD, 0x75, 0x00]); // LD (IY+0), L
    a.emit(&[0xFD, 0x74, 0x01]); // LD (IY+1), H
    a.emit(&[0xFD, 0x73, 0x02]); // LD (IY+2), E
    a.emit(&[0xFD, 0x72, 0x03]); // LD (IY+3), D
    a.ld_bc_imm(4);
    a.emit(&[0xFD, 0x09]);
    a.ret();

    // `op_pop32`: pops top i32 into DE:HL
    a.label("op_pop32");
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]);
    a.emit(&[0xFD, 0x6E, 0x00]); // LD L, (IY+0)
    a.emit(&[0xFD, 0x66, 0x01]); // LD H, (IY+1)
    a.emit(&[0xFD, 0x5E, 0x02]); // LD E, (IY+2)
    a.emit(&[0xFD, 0x56, 0x03]); // LD D, (IY+3)
    a.ret();

    // `op_pop_bool`: pops top i32 and sets Z=1 iff value == 0
    a.label("op_pop_bool");
    a.call_label("op_pop32");
    a.emit(&[0x7D, 0xB4, 0xB3, 0xB2]); // LD A, L; OR H; OR E; OR D
    a.ret();

    a.label("op_drop32");
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]);
    a.ret();

    a.label("op_drop64");
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0xFD, 0x09]);
    a.ret();

    // `op_select32`: [v1:4, v2:4, cond:4] -> [cond != 0 ? v1 : v2]
    a.label("op_select32");
    a.call_label("op_pop_bool");
    a.jr_z_label("op_select32_false");
    a.jp_label("op_drop32");
    a.label("op_select32_false");
    a.push_iy();
    a.pop_hl();
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0x09]); // HL = IY - 4 (v2)
    a.push_hl();
    a.pop_de();
    a.emit(&[0xEB]); // DE = IY - 4
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0x09]); // HL = IY - 8 (v1)
    a.emit(&[0xEB]); // HL = v2, DE = v1
    a.ld_bc_imm(4);
    a.ldir();
    a.jp_label("op_drop32");

    // `op_select64`: [v1:8, v2:8, cond:4] -> [cond != 0 ? v1 : v2]
    a.label("op_select64");
    a.call_label("op_pop_bool");
    a.jr_z_label("op_select64_false");
    a.jp_label("op_drop64");
    a.label("op_select64_false");
    a.push_iy();
    a.pop_hl();
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0x09]); // HL = IY - 8 (v2)
    a.push_hl();
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0x09]); // HL = IY - 16 (v1)
    a.emit(&[0xEB]); // DE = v1
    a.pop_hl(); // HL = v2
    a.ld_bc_imm(8);
    a.ldir();
    a.jp_label("op_drop64");

    // `op_unwind`: C = arity_bytes (0/4/8/..), DE = drop_bytes (>0)
    // Moves top C bytes down by DE bytes and sets IY -= DE.
    a.label("op_unwind");
    a.push_iy();
    a.pop_hl();
    a.ld_b_imm(0);
    a.emit(&[0xAF]); // clear carry
    a.emit(&[0xED, 0x42]); // SBC HL, BC -> HL = src = IY - arity
    a.push_hl();
    a.emit(&[0xAF]);
    a.emit(&[0xED, 0x52]); // SBC HL, DE -> HL = dst = IY - arity - drop
    a.emit(&[0xEB]); // DE = dst
    a.pop_hl(); // HL = src
    a.emit(&[0x79, 0xB7]); // LD A, C; OR A
    a.jr_z_label("op_unwind_set_iy");
    a.ld_b_imm(0);
    a.ldir(); // copies arity bytes forward; DE ends at dst + arity = IY - drop!
    a.label("op_unwind_set_iy");
    a.push_de();
    a.pop_iy();
    a.ret();

    // Locals (BC = byte_offset from IX)
    a.label("op_local_get32");
    a.push_ix();
    a.pop_hl();
    a.emit(&[0x09]); // HL = IX + BC
    a.push_iy();
    a.pop_de();
    a.ld_bc_imm(4);
    a.ldir();
    a.push_de();
    a.pop_iy();
    a.ret();

    a.label("op_local_get64");
    a.push_ix();
    a.pop_hl();
    a.emit(&[0x09]);
    a.push_iy();
    a.pop_de();
    a.ld_bc_imm(8);
    a.ldir();
    a.push_de();
    a.pop_iy();
    a.ret();

    a.label("op_local_set32");
    a.push_ix();
    a.pop_hl();
    a.emit(&[0x09]);
    a.emit(&[0xEB]); // DE = IX + offset
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]); // IY -= 4
    a.push_iy();
    a.pop_hl();
    a.ld_bc_imm(4);
    a.ldir();
    a.ret();

    a.label("op_local_set64");
    a.push_ix();
    a.pop_hl();
    a.emit(&[0x09]);
    a.emit(&[0xEB]);
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0xFD, 0x09]); // IY -= 8
    a.push_iy();
    a.pop_hl();
    a.ld_bc_imm(8);
    a.ldir();
    a.ret();

    a.label("op_local_tee32");
    a.push_ix();
    a.pop_hl();
    a.emit(&[0x09]);
    a.emit(&[0xEB]); // DE = IX + offset
    a.push_iy();
    a.pop_hl();
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0x09]); // HL = IY - 4
    a.ld_bc_imm(4);
    a.ldir();
    a.ret();

    a.label("op_local_tee64");
    a.push_ix();
    a.pop_hl();
    a.emit(&[0x09]);
    a.emit(&[0xEB]);
    a.push_iy();
    a.pop_hl();
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0x09]);
    a.ld_bc_imm(8);
    a.ldir();
    a.ret();

    // Globals (HL = GLOBALS_BASE + idx * 8)
    a.label("op_global_get32");
    a.push_iy();
    a.pop_de();
    a.ld_bc_imm(4);
    a.ldir();
    a.push_de();
    a.pop_iy();
    a.ret();

    a.label("op_global_get64");
    a.push_iy();
    a.pop_de();
    a.ld_bc_imm(8);
    a.ldir();
    a.push_de();
    a.pop_iy();
    a.ret();

    a.label("op_global_set32");
    a.emit(&[0xEB]); // DE = global slot
    a.ld_bc_imm(0xFFFC);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_bc_imm(4);
    a.ldir();
    a.ret();

    a.label("op_global_set64");
    a.emit(&[0xEB]);
    a.ld_bc_imm(0xFFF8);
    a.emit(&[0xFD, 0x09]);
    a.push_iy();
    a.pop_hl();
    a.ld_bc_imm(8);
    a.ldir();
    a.ret();

    // `op_epilogue`: C = results_bytes (0, 4, 8, ..)
    // Copies top C bytes from (IY - C) to (IX), sets IY = IX + C, and returns to `op_call`!
    a.label("op_epilogue");
    a.emit(&[0x79, 0xB7]); // LD A, C; OR A
    a.jr_nz_label("op_epilogue_has_res");
    a.push_ix();
    a.pop_iy();
    a.ret();
    a.label("op_epilogue_has_res");
    a.ld_b_imm(0);
    a.push_iy();
    a.pop_hl();
    a.emit(&[0xAF, 0xED, 0x42]); // OR A; SBC HL, BC -> HL = IY - results
    a.push_ix();
    a.pop_de(); // DE = IX
    a.ldir(); // copies BC bytes to (IX); DE ends at IX + results!
    a.push_de();
    a.pop_iy();
    a.ret();

    // `op_call`: DE = Wasm func_idx (0..4095)
    // Directory entry in Bank `FUNC_DIR_FIRST_BANK + (func_idx >> 11)` at `0x4000 + (func_idx & 0x07FF) * 8`:
    //   +0: code_bank (u8), +1: results_bytes (u8), +2..4: code_addr (u16),
    //   +4..6: params_bytes (u16), +6..8: zero_locals_bytes (u16)
    a.label("op_call");
    a.push_ix();
    a.ld_a_mem(CUR_ROM_BANK);
    a.push_af();

    // dir_bank = FUNC_DIR_FIRST_BANK + (D >> 3)
    a.emit(&[0x7A, 0xCB, 0x3F, 0xCB, 0x3F, 0xCB, 0x3F]); // LD A, D; SRL A; SRL A; SRL A
    a.emit(&[0xC6, FUNC_DIR_FIRST_BANK]); // ADD A, FUNC_DIR_FIRST_BANK
    a.ld_mem_a(CUR_ROM_BANK);
    a.ld_mem_a(MAPPER_SLOT1);

    // HL = 0x4000 + (DE & 0x07FF) * 8
    a.emit(&[0x7A, 0xE6, 0x07, 0x67, 0x6B]); // LD A, D; AND 7; LD H, A; LD L, E
    a.emit(&[0x29, 0x29, 0x29]); // HL *= 8
    a.ld_bc_imm(FUNC_DIR_BASE);
    a.emit(&[0x09]); // HL = entry ptr

    a.emit(&[0x7E]); // A = code_bank
    a.ld_mem_a(VDP_STAGE_BUF);
    a.emit(&[0x23, 0x23]); // skip +1 (results_bytes), point to +2 (code_addr)
    a.emit(&[0x5E, 0x23, 0x56, 0x23]); // DE = code_addr
    a.ld_mem_de(VDP_STAGE_BUF + 2);
    a.emit(&[0x4E, 0x23, 0x46, 0x23]); // BC = params_bytes
    // New IX = IY - params_bytes
    a.push_hl();
    a.push_iy();
    a.pop_hl();
    a.emit(&[0xAF, 0xED, 0x42]); // SBC HL, BC
    a.push_hl();
    a.pop_ix();
    a.pop_hl();

    // BC = zero_locals_bytes
    a.emit(&[0x4E, 0x23, 0x46]); // LD C, (HL); INC HL; LD B, (HL)
    a.emit(&[0x78, 0xB1]); // LD A, B; OR C
    a.jr_z_label("op_call_locals_ready");
    a.push_iy();
    a.pop_hl();
    a.label("op_call_zero_loop");
    a.emit(&[0x36, 0x00, 0x23]); // LD (HL), 0; INC HL
    a.emit(&[0x0B, 0x78, 0xB1]); // DEC BC; LD A, B; OR C
    a.jr_nz_label("op_call_zero_loop");
    a.push_hl();
    a.pop_iy();
    a.label("op_call_locals_ready");

    // Switch Slot 1 to callee's code_bank and CALL callee's code_addr!
    a.ld_a_mem(VDP_STAGE_BUF);
    a.ld_mem_a(CUR_ROM_BANK);
    a.ld_mem_a(MAPPER_SLOT1);
    a.ld_hl_mem(VDP_STAGE_BUF + 2);
    a.call_label("call_hl_trampoline");

    // Restore caller's CUR_ROM_BANK and IX!
    a.pop_af();
    a.ld_mem_a(CUR_ROM_BANK);
    a.ld_mem_a(MAPPER_SLOT1);
    a.pop_ix();
    a.ret();

    a.label("call_hl_trampoline");
    a.jp_hl();

    // `op_call_indirect`: BC = expected_type_idx, top of Wasm stack = table_elem_idx (i32)
    a.label("op_call_indirect");
    a.ld_mem_bc(TMP_U16); // save expected_type_idx
    a.call_label("op_pop32"); // DE:HL = table_elem_idx
    // Bounds check: DE == 0 and HL < 2048 (0x0800)
    a.emit(&[0x7A, 0xB3]); // LD A, D; OR E
    a.jp_nz_label("op_trap");
    a.emit(&[0x7C, 0xFE, 0x08]); // LD A, H; CP 0x08
    a.jp_nc_label("op_trap");

    // Read indirect_table[HL] in META_BANK (Bank 2) at INDIRECT_TABLE_BASE + HL * 2
    a.ld_a_imm(META_BANK);
    a.ld_mem_a(MAPPER_SLOT1); // temporary; op_call saves/restores CUR_ROM_BANK!
    a.emit(&[0x29]); // HL *= 2
    a.ld_bc_imm(INDIRECT_TABLE_BASE);
    a.emit(&[0x09]);
    a.emit(&[0x5E, 0x23, 0x56]); // DE = func_idx (0xFFFF = null -> trap)
    a.emit(&[0x7A, 0xA3, 0x3C]); // LD A, D; AND E; INC A (0 if 0xFFFF)
    a.jp_z_label("op_trap");

    // Verify func_type_ids[DE] == TMP_U16 (`FUNC_TYPES_BASE + DE * 2`)
    a.push_de();
    a.emit(&[0xEB, 0x29]); // HL = DE * 2
    a.ld_bc_imm(FUNC_TYPES_BASE);
    a.emit(&[0x09]);
    a.emit(&[0x5E, 0x23, 0x56]); // DE = actual_type_idx
    a.ld_hl_mem(TMP_U16);
    a.emit(&[0xAF, 0xED, 0x52]); // SBC HL, DE
    a.pop_de(); // DE = func_idx
    a.jp_nz_label("op_trap");

    // Restore caller's CUR_ROM_BANK shadow before jumping into `op_call` so `op_call` pushes caller's real bank!
    a.ld_a_mem(CUR_ROM_BANK);
    a.ld_mem_a(MAPPER_SLOT1);
    a.jp_label("op_call");
}
