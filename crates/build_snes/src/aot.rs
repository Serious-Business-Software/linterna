//! Native 16-bit WDC 65C816 Ahead-Of-Time (AOT) compiler and LoROM `.sfc` cartridge linker.

use crate::aot_runtime::{emit_hardware_kernel, emit_intrinsics};
use crate::settings::Region;
use crate::wasm_ir::{BlockSig, FuncIr, IrOp, ValWidth, WasmModule};
use anyhow::{Result, bail, ensure};

pub const WASM_LINEAR_BASE: u32 = 0x007E_2000;
/// 120 KiB WRAM (`$7E:2000..$7F:FFFF`) + 448 KiB LoROM Cartridge RAM (`$70..$7D:$0000..$7FFF`) = 568 KiB linear budget!
pub const WASM_MAX_LINEAR_BYTES: u32 = 0x0008_E000;
pub(crate) const GLOBALS_BASE: u16 = 0x0050;
const MAX_GLOBALS: usize = 48;
pub(crate) const HW_STACK_TOP: u16 = 0x05FF;
pub(crate) const OP_STACK_INIT: u16 = 0x0C00;
pub(crate) const LOCAL_STACK_INIT: u16 = 0x0C00;

/// Parsed 64-byte Super NES Internal Cartridge Header at `$00:FFB0..$00:FFFF` (LoROM file offset `0x7FB0..0x7FFF`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoRomHeader {
    pub maker_code: [u8; 2],
    pub game_code: [u8; 4],
    pub title: [u8; 21],
    pub map_mode: u8,
    pub cartridge_type: u8,
    pub rom_size_code: u8,
    pub sram_size_code: u8,
    pub country_code: u8,
    pub developer_id: u8,
    pub mask_rom_version: u8,
    pub complement: u16,
    pub checksum: u16,
    pub native_nmi: u16,
    pub emulation_reset: u16,
}

impl LoRomHeader {
    /// Reads the 64-byte LoROM internal header from `rom[0x7FB0..0x8000]`.
    pub fn read(rom: &[u8]) -> Result<LoRomHeader> {
        ensure!(
            rom.len() >= 0x8000,
            "ROM is too small ({} bytes) to hold a LoROM header at 0x7FB0",
            rom.len()
        );
        let mut maker_code = [0u8; 2];
        maker_code.copy_from_slice(&rom[0x7FB0..0x7FB2]);
        let mut game_code = [0u8; 4];
        game_code.copy_from_slice(&rom[0x7FB2..0x7FB6]);
        let mut title = [0u8; 21];
        title.copy_from_slice(&rom[0x7FC0..0x7FD5]);
        Ok(LoRomHeader {
            maker_code,
            game_code,
            title,
            map_mode: rom[0x7FD5],
            cartridge_type: rom[0x7FD6],
            rom_size_code: rom[0x7FD7],
            sram_size_code: rom[0x7FD8],
            country_code: rom[0x7FD9],
            developer_id: rom[0x7FDA],
            mask_rom_version: rom[0x7FDB],
            complement: u16::from_le_bytes([rom[0x7FDC], rom[0x7FDD]]),
            checksum: u16::from_le_bytes([rom[0x7FDE], rom[0x7FDF]]),
            native_nmi: u16::from_le_bytes([rom[0x7FEA], rom[0x7FEB]]),
            emulation_reset: u16::from_le_bytes([rom[0x7FFC], rom[0x7FFD]]),
        })
    }
}

/// Multi-bank LoROM code & data emitter (`$80:8000..$FF:FFFF`, 32 KB per bank).
pub(crate) struct RomBuilder {
    pub banks: Vec<Vec<u8>>,
    pub cur_bank: usize,
}

impl RomBuilder {
    fn new() -> RomBuilder {
        RomBuilder {
            banks: vec![Vec::with_capacity(0x8000), Vec::with_capacity(0x8000)],
            cur_bank: 0,
        }
    }

    pub fn select_bank(&mut self, bank: usize) {
        while self.banks.len() <= bank {
            self.banks.push(Vec::with_capacity(0x8000));
        }
        self.cur_bank = bank;
    }

    fn bank_limit(&self) -> usize {
        if self.cur_bank == 0 { 0x7FA8 } else { 0x7FF0 }
    }

    pub fn ensure_space(&mut self, need: usize, emit_jml_bridge: bool) -> Result<()> {
        let limit = self.bank_limit();
        let used = self.banks[self.cur_bank].len();
        if used + need + 4 <= limit {
            return Ok(());
        }
        ensure!(
            self.cur_bank > 0,
            "Bank $80 kernel/intrinsics exceeded 32 KB ({used} + {need} bytes)"
        );
        ensure!(
            self.cur_bank < 127,
            "compiled ROM exceeds 4 MB FastROM LoROM limit (128 banks)"
        );
        let next_bank = self.cur_bank + 1;
        if emit_jml_bridge {
            let target = ((0x80 + next_bank as u32) << 16) | 0x8000;
            self.banks[self.cur_bank].extend_from_slice(&[
                0x5C,
                (target & 0xFF) as u8,
                ((target >> 8) & 0xFF) as u8,
                ((target >> 16) & 0xFF) as u8,
            ]);
        }
        self.select_bank(next_bank);
        Ok(())
    }

    pub fn here(&self) -> u32 {
        let bank_byte = 0x80 + (self.cur_bank as u32);
        let addr16 = 0x8000 + (self.banks[self.cur_bank].len() as u32);
        (bank_byte << 16) | addr16
    }

    pub fn emit(&mut self, bytes: &[u8]) {
        self.banks[self.cur_bank].extend_from_slice(bytes);
    }

    pub fn patch24(&mut self, patch_site_addr24: u32, target_addr24: u32) {
        let bank_idx = (((patch_site_addr24 >> 16) & 0xFF) - 0x80) as usize;
        let off = ((patch_site_addr24 & 0xFFFF) - 0x8000) as usize;
        self.banks[bank_idx][off] = (target_addr24 & 0xFF) as u8;
        self.banks[bank_idx][off + 1] = ((target_addr24 >> 8) & 0xFF) as u8;
        self.banks[bank_idx][off + 2] = ((target_addr24 >> 16) & 0xFF) as u8;
    }

    pub fn patch_rel8(&mut self, branch_operand_addr24: u32, target_addr24: u32) {
        let bank_idx = (((branch_operand_addr24 >> 16) & 0xFF) - 0x80) as usize;
        let off = ((branch_operand_addr24 & 0xFFFF) - 0x8000) as usize;
        let next_pc = (branch_operand_addr24 & 0xFFFF) as i32 + 1;
        let dst_pc = (target_addr24 & 0xFFFF) as i32;
        let rel = dst_pc - next_pc;
        assert!(
            (-128..=127).contains(&rel),
            "65C816 rel8 branch out of range ({rel})"
        );
        self.banks[bank_idx][off] = (rel as i8) as u8;
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Intrinsics {
    pub i32_load_0: u32,
    pub i32_load_off: u32,
    pub i64_load_0: u32,
    pub i64_load_off: u32,
    pub load8u_0: u32,
    pub load8u_off: u32,
    pub load8s_0: u32,
    pub load8s_off: u32,
    pub load16u_0: u32,
    pub load16u_off: u32,
    pub load16s_0: u32,
    pub load16s_off: u32,
    pub i64_load8s_0: u32,
    pub i64_load8s_off: u32,
    pub i64_load16s_0: u32,
    pub i64_load16s_off: u32,
    pub i64_load32s_0: u32,
    pub i64_load32s_off: u32,

    pub i32_store_0: u32,
    pub i32_store_off: u32,
    pub i64_store_0: u32,
    pub i64_store_off: u32,
    pub store8_0: u32,
    pub store8_off: u32,
    pub store16_0: u32,
    pub store16_off: u32,

    pub memory_size: u32,
    pub memory_grow: u32,
    pub memory_copy: u32,
    pub memory_fill: u32,

    pub i32_add: u32,
    pub i32_sub: u32,
    pub i32_and: u32,
    pub i32_or: u32,
    pub i32_xor: u32,
    pub i32_mul: u32,
    pub i32_div_u: u32,
    pub i32_rem_u: u32,
    pub i32_div_s: u32,
    pub i32_rem_s: u32,
    pub i32_shl: u32,
    pub i32_shr_u: u32,
    pub i32_shr_s: u32,
    pub i32_rotl: u32,
    pub i32_rotr: u32,
    pub i32_clz: u32,
    pub i32_ctz: u32,
    pub i32_popcnt: u32,
    pub i32_eqz: u32,
    pub i32_eq: u32,
    pub i32_ne: u32,
    pub i32_lt_u: u32,
    pub i32_gt_u: u32,
    pub i32_le_u: u32,
    pub i32_ge_u: u32,
    pub i32_lt_s: u32,
    pub i32_gt_s: u32,
    pub i32_le_s: u32,
    pub i32_ge_s: u32,

    pub i64_add: u32,
    pub i64_sub: u32,
    pub i64_and: u32,
    pub i64_or: u32,
    pub i64_xor: u32,
    pub i64_mul: u32,
    pub i64_div_u: u32,
    pub i64_rem_u: u32,
    pub i64_div_s: u32,
    pub i64_rem_s: u32,
    pub i64_shl: u32,
    pub i64_shr_u: u32,
    pub i64_shr_s: u32,
    pub i64_rotl: u32,
    pub i64_rotr: u32,
    pub i64_clz: u32,
    pub i64_ctz: u32,
    pub i64_popcnt: u32,
    pub i64_eqz: u32,
    pub i64_eq: u32,
    pub i64_ne: u32,
    pub i64_lt_u: u32,
    pub i64_gt_u: u32,
    pub i64_le_u: u32,
    pub i64_ge_u: u32,
    pub i64_lt_s: u32,
    pub i64_gt_s: u32,
    pub i64_le_s: u32,
    pub i64_ge_s: u32,

    pub select_op: u32,
    pub i64_extend_i32_s: u32,
    pub i64_extend_i32_u: u32,
    pub i32_extend8_s: u32,
    pub i32_extend16_s: u32,
    pub i64_extend8_s: u32,
    pub i64_extend16_s: u32,
    pub i64_extend32_s: u32,
    pub call_indirect: u32,
}

/// Compiles a WebAssembly module exporting `snes_boot`, `snes_step(pad1, pad2) -> u32`, and `snes_ppu_ptr() -> u32`
/// directly into a bootable native 16-bit WDC 65C816 FastROM LoROM `.sfc` cartridge binary.
pub fn compile_wasm_to_snes_rom(
    wasm_bytes: &[u8],
    raw_title: &str,
    region: Region,
    mask_rom_version: u8,
) -> Result<Vec<u8>> {
    let module = WasmModule::parse(wasm_bytes)?;
    ensure!(
        module.globals.len() <= MAX_GLOBALS,
        "Wasm module declares {} globals (max {MAX_GLOBALS})",
        module.globals.len()
    );

    let boot_idx = *module
        .exports
        .get("snes_boot")
        .ok_or_else(|| anyhow::anyhow!("Wasm module does not export `snes_boot`"))?;
    let step_idx = *module
        .exports
        .get("snes_step")
        .ok_or_else(|| anyhow::anyhow!("Wasm module does not export `snes_step`"))?;
    let ppu_ptr_idx = *module
        .exports
        .get("snes_ppu_ptr")
        .ok_or_else(|| anyhow::anyhow!("Wasm module does not export `snes_ppu_ptr`"))?;

    for seg in &module.data {
        let end = u64::from(seg.offset) + (seg.bytes.len() as u64);
        ensure!(
            end <= u64::from(WASM_MAX_LINEAR_BYTES),
            "Wasm data segment [0x{:X}..0x{:X}] exceeds 568 KiB SNES WRAM + Cartridge RAM budget",
            seg.offset,
            end
        );
    }

    let mut rb = RomBuilder::new();

    // 1. Reserve Indirect Function Table in Bank 1.
    rb.select_bank(1);
    let fn_table_addr24 = rb.here();
    let table_len = module.table.len();
    rb.ensure_space(table_len * 4 + 16, false)?;
    for _ in 0..table_len {
        rb.emit(&[0, 0, 0, 0]);
    }

    // 2. Pack Wasm Active Data Segments into Banks 1+ (`<= 16 KiB` chunks aligned within destination SNES RAM banks).
    let mut seg_descriptors: Vec<(u32, u32, u16)> = Vec::new();
    for seg in &module.data {
        let mut cursor = 0usize;
        while cursor < seg.bytes.len() {
            let wasm_off = seg.offset + (cursor as u32);
            let dst_bank_room = if wasm_off < 0x0000_E000 {
                (0x0000_E000 - wasm_off) as usize
            } else if wasm_off < 0x0001_E000 {
                (0x0001_E000 - wasm_off) as usize
            } else {
                (0x8000 - ((wasm_off - 0x0001_E000) & 0x7FFF)) as usize
            };
            let chunk_len = (seg.bytes.len() - cursor).min(16384).min(dst_bank_room);
            rb.ensure_space(chunk_len + 16, false)?;
            let rom_src = rb.here();
            rb.emit(&seg.bytes[cursor..cursor + chunk_len]);
            let wram_dst = WASM_LINEAR_BASE + wasm_off;
            seg_descriptors.push((rom_src, wram_dst, chunk_len as u16));
            cursor += chunk_len;
        }
    }

    // 3. Emit Bank $80 Runtime Intrinsics.
    rb.select_bank(0);
    let intr = emit_intrinsics(&mut rb, fn_table_addr24, table_len as u16);

    // 4. AOT-compile every Wasm function into Banks 1+.
    rb.select_bank(rb.banks.len() - 1);
    let mut fn_addrs = vec![0u32; module.funcs.len()];
    let mut call_fixups: Vec<(u32, u32)> = Vec::new();

    for (fn_idx, func) in module.funcs.iter().enumerate() {
        rb.ensure_space(128, false)?;
        fn_addrs[fn_idx] = rb.here();
        compile_function(&mut rb, &module, func, &intr, &mut call_fixups)?;
    }

    for (patch_at, target_fn) in call_fixups {
        let addr = *fn_addrs
            .get(target_fn as usize)
            .ok_or_else(|| anyhow::anyhow!("call to invalid function index {target_fn}"))?;
        rb.patch24(patch_at, addr);
    }
    for (slot, entry) in module.table.iter().enumerate() {
        if let Some(fn_idx) = entry {
            let addr = fn_addrs[*fn_idx as usize];
            rb.patch24(fn_table_addr24 + (slot as u32) * 4, addr);
        }
    }

    // 5. Emit Bank $80 Hardware Boot Routine, SPC700 IPL Uploader, and VBlank NMI ISR.
    rb.select_bank(0);
    let (reset_addr16, nmi_addr16, irq_rti_addr16) = emit_hardware_kernel(
        &mut rb,
        &module,
        &seg_descriptors,
        module.start_func.map(|i| fn_addrs[i as usize]),
        fn_addrs[boot_idx as usize],
        fn_addrs[step_idx as usize],
        fn_addrs[ppu_ptr_idx as usize],
    )?;

    // 6. Link power-of-two LoROM `.sfc` image (>= 256 KB) and write internal header + exact checksum!
    let total_banks = rb.banks.len().max(8).next_power_of_two();
    ensure!(
        total_banks <= 128,
        "ROM requires {total_banks} banks, exceeding 128-bank (4 MB) LoROM limit"
    );

    let rom_bytes_len = total_banks * 0x8000;
    let mut rom = vec![0u8; rom_bytes_len];
    for (i, bank) in rb.banks.iter().enumerate() {
        let base = i * 0x8000;
        rom[base..base + bank.len()].copy_from_slice(bank);
    }

    let mut title = [b' '; 21];
    let mut game_code = *b"SNES";
    let mut code_i = 0;
    for (i, b) in raw_title.trim().bytes().take(21).enumerate() {
        let up = b.to_ascii_uppercase();
        title[i] = if (0x20..=0x7E).contains(&up) {
            up
        } else {
            b' '
        };
        if (up.is_ascii_uppercase() || up.is_ascii_digit()) && code_i < 4 {
            game_code[code_i] = up;
            code_i += 1;
        }
    }

    rom[0x7FB0..0x7FB2].copy_from_slice(b"LN");
    rom[0x7FB2..0x7FB6].copy_from_slice(&game_code);
    rom[0x7FB6..0x7FC0].fill(0x00);
    rom[0x7FC0..0x7FD5].copy_from_slice(&title);
    rom[0x7FD5] = 0x30; // FastROM LoROM ($30)
    rom[0x7FD6] = 0x02; // Cartridge Type: ROM + RAM + Battery ($02)
    let kb = (rom_bytes_len / 1024) as u32;
    rom[0x7FD7] = kb.trailing_zeros() as u8;
    rom[0x7FD8] = 0x09; // 512 KiB Battery-Backed Cartridge RAM ($70..$7D)
    rom[0x7FD9] = region.country_code();
    rom[0x7FDA] = 0x33;
    rom[0x7FDB] = mask_rom_version;

    // Pre-fill complement = 0xFFFF, checksum = 0x0000 (invariant 4-byte sum = 510)
    rom[0x7FDC] = 0xFF;
    rom[0x7FDD] = 0xFF;
    rom[0x7FDE] = 0x00;
    rom[0x7FDF] = 0x00;

    write_u16_at(&mut rom, 0x7FE4, irq_rti_addr16);
    write_u16_at(&mut rom, 0x7FE6, irq_rti_addr16);
    write_u16_at(&mut rom, 0x7FE8, irq_rti_addr16);
    write_u16_at(&mut rom, 0x7FEA, nmi_addr16);
    write_u16_at(&mut rom, 0x7FEE, irq_rti_addr16);

    write_u16_at(&mut rom, 0x7FF4, irq_rti_addr16);
    write_u16_at(&mut rom, 0x7FF8, irq_rti_addr16);
    write_u16_at(&mut rom, 0x7FFA, irq_rti_addr16);
    write_u16_at(&mut rom, 0x7FFC, reset_addr16);
    write_u16_at(&mut rom, 0x7FFE, irq_rti_addr16);

    let checksum = rom
        .iter()
        .map(|&b| u16::from(b))
        .fold(0u16, u16::wrapping_add);
    let complement = checksum ^ 0xFFFF;
    write_u16_at(&mut rom, 0x7FDC, complement);
    write_u16_at(&mut rom, 0x7FDE, checksum);

    Ok(rom)
}

fn write_u16_at(buf: &mut [u8], pos: usize, val: u16) {
    let [lo, hi] = val.to_le_bytes();
    buf[pos] = lo;
    buf[pos + 1] = hi;
}

pub(crate) fn emit_lda_imm16(rb: &mut RomBuilder, v: u16) {
    let [lo, hi] = v.to_le_bytes();
    rb.emit(&[0xA9, lo, hi]);
}
pub(crate) fn emit_lda_imm8(rb: &mut RomBuilder, v: u8) {
    rb.emit(&[0xA9, v]);
}
pub(crate) fn emit_ldx_imm16(rb: &mut RomBuilder, v: u16) {
    let [lo, hi] = v.to_le_bytes();
    rb.emit(&[0xA2, lo, hi]);
}
pub(crate) fn emit_ldy_imm16(rb: &mut RomBuilder, v: u16) {
    let [lo, hi] = v.to_le_bytes();
    rb.emit(&[0xA0, lo, hi]);
}
pub(crate) fn emit_lda_abs_x(rb: &mut RomBuilder, off: u16) {
    let [lo, hi] = off.to_le_bytes();
    rb.emit(&[0xBD, lo, hi]);
}
pub(crate) fn emit_sta_abs_x(rb: &mut RomBuilder, off: u16) {
    let [lo, hi] = off.to_le_bytes();
    rb.emit(&[0x9D, lo, hi]);
}
pub(crate) fn emit_stz_abs_x(rb: &mut RomBuilder, off: u16) {
    let [lo, hi] = off.to_le_bytes();
    rb.emit(&[0x9E, lo, hi]);
}
fn emit_lda_abs_y(rb: &mut RomBuilder, off: u16) {
    let [lo, hi] = off.to_le_bytes();
    rb.emit(&[0xB9, lo, hi]);
}
fn emit_sta_abs_y(rb: &mut RomBuilder, off: u16) {
    let [lo, hi] = off.to_le_bytes();
    rb.emit(&[0x99, lo, hi]);
}
pub(crate) fn emit_jsl(rb: &mut RomBuilder, target24: u32) {
    rb.emit(&[
        0x22,
        (target24 & 0xFF) as u8,
        ((target24 >> 8) & 0xFF) as u8,
        ((target24 >> 16) & 0xFF) as u8,
    ]);
}
fn emit_jsl_placeholder(rb: &mut RomBuilder) -> u32 {
    rb.emit(&[0x22]);
    let at = rb.here();
    rb.emit(&[0, 0, 0]);
    at
}
pub(crate) fn emit_jml(rb: &mut RomBuilder, target24: u32) {
    rb.emit(&[
        0x5C,
        (target24 & 0xFF) as u8,
        ((target24 >> 8) & 0xFF) as u8,
        ((target24 >> 16) & 0xFF) as u8,
    ]);
}
fn emit_jml_placeholder(rb: &mut RomBuilder) -> u32 {
    rb.emit(&[0x5C]);
    let at = rb.here();
    rb.emit(&[0, 0, 0]);
    at
}
pub(crate) fn emit_add_x(rb: &mut RomBuilder, delta: i32) {
    if delta == 0 {
        return;
    }
    if (1..=4).contains(&delta) {
        for _ in 0..delta {
            rb.emit(&[0xE8]);
        }
    } else if (-4..=-1).contains(&delta) {
        for _ in 0..(-delta) {
            rb.emit(&[0xCA]);
        }
    } else if delta > 0 {
        let [lo, hi] = (delta as u16).to_le_bytes();
        rb.emit(&[0x8A, 0x18, 0x69, lo, hi, 0xAA]);
    } else {
        let [lo, hi] = ((-delta) as u16).to_le_bytes();
        rb.emit(&[0x8A, 0x38, 0xE9, lo, hi, 0xAA]);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameKind {
    Function,
    Block,
    Loop,
    If,
}

struct ControlFrame {
    kind: FrameKind,
    base_depth: u32,
    sig: BlockSig,
    loop_top: Option<u32>,
    end_patches: Vec<u32>,
    else_patch: Option<u32>,
    unreachable: bool,
}

impl ControlFrame {
    fn branch_arity(&self) -> u32 {
        match self.kind {
            FrameKind::Loop => self.sig.params,
            FrameKind::Function | FrameKind::Block | FrameKind::If => self.sig.results,
        }
    }
}

fn emit_function_epilogue(rb: &mut RomBuilder, results: &[ValWidth]) {
    if results.is_empty() {
        // PLX (restore entry_X); PLA; STA $18 (WLP); PLA; STA $1A (WFP); RTL
        rb.emit(&[0xFA, 0x68, 0x85, 0x18, 0x68, 0x85, 0x1A, 0x6B]);
    } else {
        // Save single return value at TOS ($0000,X) into R0 ($00..$06), restore entry_X, push return value!
        let is_64 = results[0] == ValWidth::B64;
        emit_lda_abs_x(rb, 0);
        rb.emit(&[0x85, 0x00]);
        emit_lda_abs_x(rb, 2);
        rb.emit(&[0x85, 0x02]);
        if is_64 {
            emit_lda_abs_x(rb, 4);
            rb.emit(&[0x85, 0x04]);
            emit_lda_abs_x(rb, 6);
            rb.emit(&[0x85, 0x06]);
        }
        rb.emit(&[0xFA]); // PLX -> X = entry_X
        emit_add_x(rb, -8);
        rb.emit(&[0xA5, 0x00]);
        emit_sta_abs_x(rb, 0);
        rb.emit(&[0xA5, 0x02]);
        emit_sta_abs_x(rb, 2);
        if is_64 {
            rb.emit(&[0xA5, 0x04]);
            emit_sta_abs_x(rb, 4);
            rb.emit(&[0xA5, 0x06]);
            emit_sta_abs_x(rb, 6);
        } else {
            emit_stz_abs_x(rb, 4);
            emit_stz_abs_x(rb, 6);
        }
        rb.emit(&[0x68, 0x85, 0x18, 0x68, 0x85, 0x1A, 0x6B]);
    }
}

fn emit_unconditional_branch(
    rb: &mut RomBuilder,
    frames: &mut [ControlFrame],
    curr_depth: u32,
    rel_depth: u32,
) -> Result<()> {
    let len = frames.len();
    let idx = len
        .checked_sub(1 + (rel_depth as usize))
        .ok_or_else(|| anyhow::anyhow!("branch depth {rel_depth} exceeds control stack ({len})"))?;
    let arity = frames[idx].branch_arity();
    let target_depth = frames[idx].base_depth + arity;
    let drop_slots = curr_depth.saturating_sub(target_depth);
    if drop_slots > 0 {
        if arity == 0 {
            emit_add_x(rb, (drop_slots * 8) as i32);
        } else {
            let dst_off = (drop_slots * 8) as u16;
            for w in [0u16, 2, 4, 6] {
                emit_lda_abs_x(rb, w);
                emit_sta_abs_x(rb, dst_off + w);
            }
            emit_add_x(rb, (drop_slots * 8) as i32);
        }
    }
    if let Some(loop_top) = frames[idx].loop_top {
        emit_jml(rb, loop_top);
    } else {
        let patch = emit_jml_placeholder(rb);
        frames[idx].end_patches.push(patch);
    }
    Ok(())
}

fn emit_mem_op(rb: &mut RomBuilder, offset: u32, intr_zero: u32, intr_off: u32) {
    if offset == 0 {
        emit_jsl(rb, intr_zero);
    } else {
        emit_lda_imm16(rb, (offset & 0xFFFF) as u16);
        rb.emit(&[0x85, 0x08]);
        emit_lda_imm16(rb, ((offset >> 16) & 0xFFFF) as u16);
        rb.emit(&[0x85, 0x0A]);
        emit_jsl(rb, intr_off);
    }
}

fn compile_function(
    rb: &mut RomBuilder,
    module: &WasmModule,
    func: &FuncIr,
    intr: &Intrinsics,
    call_fixups: &mut Vec<(u32, u32)>,
) -> Result<()> {
    let sig = module
        .sigs
        .get(func.sig_idx as usize)
        .ok_or_else(|| anyhow::anyhow!("invalid function signature index {}", func.sig_idx))?;

    let mut local_widths: Vec<ValWidth> =
        Vec::with_capacity(sig.params.len() + func.extra_locals.len());
    local_widths.extend_from_slice(&sig.params);
    local_widths.extend_from_slice(&func.extra_locals);

    let mut local_offsets: Vec<u16> = Vec::with_capacity(local_widths.len());
    let mut frame_bytes: u16 = 0;
    for &w in &local_widths {
        local_offsets.push(frame_bytes);
        frame_bytes = frame_bytes
            .checked_add(w.byte_len())
            .ok_or_else(|| anyhow::anyhow!("function local frame exceeds 64 KB"))?;
    }

    // Prologue:
    rb.ensure_space(64, true)?;
    rb.emit(&[
        0xA5, 0x1A, 0x48, // LDA $1A; PHA
        0xA5, 0x18, 0x48, // LDA $18; PHA
        0x85, 0x1A, // STA $1A (WFP = old WLP)
    ]);
    if frame_bytes > 0 {
        let [fl, fh] = frame_bytes.to_le_bytes();
        rb.emit(&[0x18, 0x69, fl, fh, 0x85, 0x18]);
    }

    if !local_widths.is_empty() {
        rb.emit(&[0xA4, 0x1A]); // LDY $1A
    }
    for param_i in (0..sig.params.len()).rev() {
        rb.ensure_space(40, true)?;
        let off = local_offsets[param_i];
        emit_lda_abs_x(rb, 0);
        emit_sta_abs_y(rb, off);
        emit_lda_abs_x(rb, 2);
        emit_sta_abs_y(rb, off + 2);
        if sig.params[param_i] == ValWidth::B64 {
            emit_lda_abs_x(rb, 4);
            emit_sta_abs_y(rb, off + 4);
            emit_lda_abs_x(rb, 6);
            emit_sta_abs_y(rb, off + 6);
        }
        emit_add_x(rb, 8);
    }

    if !func.extra_locals.is_empty() {
        emit_lda_imm16(rb, 0);
        for loc_i in sig.params.len()..local_widths.len() {
            rb.ensure_space(28, true)?;
            let off = local_offsets[loc_i];
            emit_sta_abs_y(rb, off);
            emit_sta_abs_y(rb, off + 2);
            if local_widths[loc_i] == ValWidth::B64 {
                emit_sta_abs_y(rb, off + 4);
                emit_sta_abs_y(rb, off + 6);
            }
        }
    }

    rb.emit(&[0xDA]); // PHX (save entry_X)

    let result_arity = sig.results.len() as u32;
    let mut frames = vec![ControlFrame {
        kind: FrameKind::Function,
        base_depth: 0,
        sig: BlockSig {
            params: 0,
            results: result_arity,
        },
        loop_top: None,
        end_patches: Vec::new(),
        else_patch: None,
        unreachable: false,
    }];
    let mut depth: u32 = 0;

    for op in &func.ops {
        rb.ensure_space(112, true)?;

        if frames.last().is_some_and(|f| f.unreachable) {
            match op {
                IrOp::Block(bs) => frames.push(ControlFrame {
                    kind: FrameKind::Block,
                    base_depth: depth,
                    sig: *bs,
                    loop_top: None,
                    end_patches: Vec::new(),
                    else_patch: None,
                    unreachable: true,
                }),
                IrOp::Loop(bs) => frames.push(ControlFrame {
                    kind: FrameKind::Loop,
                    base_depth: depth,
                    sig: *bs,
                    loop_top: Some(rb.here()),
                    end_patches: Vec::new(),
                    else_patch: None,
                    unreachable: true,
                }),
                IrOp::If(bs) => frames.push(ControlFrame {
                    kind: FrameKind::If,
                    base_depth: depth,
                    sig: *bs,
                    loop_top: None,
                    end_patches: Vec::new(),
                    else_patch: None,
                    unreachable: true,
                }),
                IrOp::Else => {
                    let frame = frames
                        .last_mut()
                        .ok_or_else(|| anyhow::anyhow!("else without matching if"))?;
                    if let Some(else_patch) = frame.else_patch.take() {
                        let else_entry = rb.here();
                        rb.patch24(else_patch, else_entry);
                        depth = frame.base_depth + frame.sig.params;
                        frame.unreachable = false;
                    }
                }
                IrOp::End => {
                    let frame = frames.pop().ok_or_else(|| anyhow::anyhow!("extra end"))?;
                    let end_here = rb.here();
                    let had_else_fallthrough = frame.else_patch.is_some();
                    if let Some(else_patch) = frame.else_patch {
                        rb.patch24(else_patch, end_here);
                    }
                    for p in &frame.end_patches {
                        rb.patch24(*p, end_here);
                    }
                    if frames.is_empty() {
                        emit_function_epilogue(rb, &sig.results);
                        return Ok(());
                    }
                    let parent_unreach = frames.last().is_some_and(|f| f.unreachable);
                    if !parent_unreach && (!frame.end_patches.is_empty() || had_else_fallthrough) {
                        depth = frame.base_depth + frame.sig.results;
                    } else if let Some(parent) = frames.last_mut() {
                        parent.unreachable = true;
                    }
                }
                _ => {}
            }
            continue;
        }

        match op {
            IrOp::Unreachable => {
                rb.emit(&[0x00, 0x00]);
                frames.last_mut().unwrap().unreachable = true;
            }
            IrOp::Nop => {}
            IrOp::Block(bs) => {
                frames.push(ControlFrame {
                    kind: FrameKind::Block,
                    base_depth: depth.saturating_sub(bs.params),
                    sig: *bs,
                    loop_top: None,
                    end_patches: Vec::new(),
                    else_patch: None,
                    unreachable: false,
                });
            }
            IrOp::Loop(bs) => {
                frames.push(ControlFrame {
                    kind: FrameKind::Loop,
                    base_depth: depth.saturating_sub(bs.params),
                    sig: *bs,
                    loop_top: Some(rb.here()),
                    end_patches: Vec::new(),
                    else_patch: None,
                    unreachable: false,
                });
            }
            IrOp::If(bs) => {
                emit_lda_abs_x(rb, 0);
                rb.emit(&[0x1D, 0x02, 0x00, 0x85, 0x00]);
                emit_add_x(rb, 8);
                depth -= 1;
                let base = depth.saturating_sub(bs.params);
                rb.emit(&[0xA5, 0x00, 0xD0, 0x04]);
                let else_patch = emit_jml_placeholder(rb);
                frames.push(ControlFrame {
                    kind: FrameKind::If,
                    base_depth: base,
                    sig: *bs,
                    loop_top: None,
                    end_patches: Vec::new(),
                    else_patch: Some(else_patch),
                    unreachable: false,
                });
            }
            IrOp::Else => {
                let frame = frames
                    .last_mut()
                    .ok_or_else(|| anyhow::anyhow!("else without if"))?;
                let end_jump = emit_jml_placeholder(rb);
                frame.end_patches.push(end_jump);
                let else_here = rb.here();
                if let Some(else_patch) = frame.else_patch.take() {
                    rb.patch24(else_patch, else_here);
                }
                depth = frame.base_depth + frame.sig.params;
            }
            IrOp::End => {
                let frame = frames.pop().ok_or_else(|| anyhow::anyhow!("extra end"))?;
                let end_here = rb.here();
                if let Some(else_patch) = frame.else_patch {
                    rb.patch24(else_patch, end_here);
                }
                for p in &frame.end_patches {
                    rb.patch24(*p, end_here);
                }
                depth = frame.base_depth + frame.sig.results;
                if frames.is_empty() {
                    emit_function_epilogue(rb, &sig.results);
                    return Ok(());
                }
            }
            IrOp::Br(rel) => {
                emit_unconditional_branch(rb, &mut frames, depth, *rel)?;
                frames.last_mut().unwrap().unreachable = true;
            }
            IrOp::BrIf(rel) => {
                emit_lda_abs_x(rb, 0);
                rb.emit(&[0x1D, 0x02, 0x00, 0x85, 0x00]);
                emit_add_x(rb, 8);
                depth -= 1;
                rb.emit(&[0xA5, 0x00, 0xD0, 0x04]);
                let skip_patch = emit_jml_placeholder(rb);
                emit_unconditional_branch(rb, &mut frames, depth, *rel)?;
                let skip_here = rb.here();
                rb.patch24(skip_patch, skip_here);
            }
            IrOp::BrTable { targets, default } => {
                emit_lda_abs_x(rb, 0);
                rb.emit(&[0x85, 0x00]);
                emit_lda_abs_x(rb, 2);
                rb.emit(&[0x85, 0x02]);
                emit_add_x(rb, 8);
                depth -= 1;

                rb.emit(&[0xA5, 0x02, 0xF0, 0x04]);
                let hi_def_patch = emit_jml_placeholder(rb);
                for (idx, &t_rel) in targets.iter().enumerate() {
                    rb.ensure_space(64, true)?;
                    let [il, ih] = (idx as u16).to_le_bytes();
                    rb.emit(&[0xA5, 0x00, 0xC9, il, ih, 0xF0, 0x04]);
                    let next_case = emit_jml_placeholder(rb);
                    emit_unconditional_branch(rb, &mut frames, depth, t_rel)?;
                    let next_here = rb.here();
                    rb.patch24(next_case, next_here);
                }
                let def_here = rb.here();
                rb.patch24(hi_def_patch, def_here);
                emit_unconditional_branch(rb, &mut frames, depth, *default)?;
                frames.last_mut().unwrap().unreachable = true;
            }
            IrOp::Return => {
                let fn_rel = (frames.len() - 1) as u32;
                emit_unconditional_branch(rb, &mut frames, depth, fn_rel)?;
                frames.last_mut().unwrap().unreachable = true;
            }
            IrOp::Call(fn_idx) => {
                let callee = module
                    .funcs
                    .get(*fn_idx as usize)
                    .ok_or_else(|| anyhow::anyhow!("call to invalid function {fn_idx}"))?;
                let csig = &module.sigs[callee.sig_idx as usize];
                let patch = emit_jsl_placeholder(rb);
                call_fixups.push((patch, *fn_idx));
                depth = depth - (csig.params.len() as u32) + (csig.results.len() as u32);
            }
            IrOp::CallIndirect { sig_idx } => {
                let csig = module
                    .sigs
                    .get(*sig_idx as usize)
                    .ok_or_else(|| anyhow::anyhow!("call_indirect invalid sig {sig_idx}"))?;
                emit_jsl(rb, intr.call_indirect);
                // Pops table_idx (1) + params, pushes results:
                depth = depth - 1 - (csig.params.len() as u32) + (csig.results.len() as u32);
            }
            IrOp::Drop => {
                emit_add_x(rb, 8);
                depth -= 1;
            }
            IrOp::Select => {
                emit_jsl(rb, intr.select_op);
                depth -= 2;
            }
            IrOp::LocalGet(idx) => {
                let i = *idx as usize;
                if i >= local_offsets.len() {
                    bail!("local.get out of bounds ({i})");
                }
                let off = local_offsets[i];
                let w = local_widths[i];
                emit_add_x(rb, -8);
                rb.emit(&[0xA4, 0x1A]); // LDY $1A
                emit_lda_abs_y(rb, off);
                emit_sta_abs_x(rb, 0);
                emit_lda_abs_y(rb, off + 2);
                emit_sta_abs_x(rb, 2);
                if w == ValWidth::B64 {
                    emit_lda_abs_y(rb, off + 4);
                    emit_sta_abs_x(rb, 4);
                    emit_lda_abs_y(rb, off + 6);
                    emit_sta_abs_x(rb, 6);
                } else {
                    emit_stz_abs_x(rb, 4);
                    emit_stz_abs_x(rb, 6);
                }
                depth += 1;
            }
            IrOp::LocalSet(idx) => {
                let i = *idx as usize;
                let off = local_offsets[i];
                let w = local_widths[i];
                rb.emit(&[0xA4, 0x1A]); // LDY $1A
                emit_lda_abs_x(rb, 0);
                emit_sta_abs_y(rb, off);
                emit_lda_abs_x(rb, 2);
                emit_sta_abs_y(rb, off + 2);
                if w == ValWidth::B64 {
                    emit_lda_abs_x(rb, 4);
                    emit_sta_abs_y(rb, off + 4);
                    emit_lda_abs_x(rb, 6);
                    emit_sta_abs_y(rb, off + 6);
                }
                emit_add_x(rb, 8);
                depth -= 1;
            }
            IrOp::LocalTee(idx) => {
                let i = *idx as usize;
                let off = local_offsets[i];
                let w = local_widths[i];
                rb.emit(&[0xA4, 0x1A]);
                emit_lda_abs_x(rb, 0);
                emit_sta_abs_y(rb, off);
                emit_lda_abs_x(rb, 2);
                emit_sta_abs_y(rb, off + 2);
                if w == ValWidth::B64 {
                    emit_lda_abs_x(rb, 4);
                    emit_sta_abs_y(rb, off + 4);
                    emit_lda_abs_x(rb, 6);
                    emit_sta_abs_y(rb, off + 6);
                }
            }
            IrOp::GlobalGet(idx) => {
                let gaddr = GLOBALS_BASE + (*idx as u16) * 8;
                let w = module.globals[*idx as usize].width;
                emit_add_x(rb, -8);
                let [g0l, g0h] = gaddr.to_le_bytes();
                let [g2l, g2h] = (gaddr + 2).to_le_bytes();
                rb.emit(&[0xAD, g0l, g0h]);
                emit_sta_abs_x(rb, 0);
                rb.emit(&[0xAD, g2l, g2h]);
                emit_sta_abs_x(rb, 2);
                if w == ValWidth::B64 {
                    let [g4l, g4h] = (gaddr + 4).to_le_bytes();
                    let [g6l, g6h] = (gaddr + 6).to_le_bytes();
                    rb.emit(&[0xAD, g4l, g4h]);
                    emit_sta_abs_x(rb, 4);
                    rb.emit(&[0xAD, g6l, g6h]);
                    emit_sta_abs_x(rb, 6);
                } else {
                    emit_stz_abs_x(rb, 4);
                    emit_stz_abs_x(rb, 6);
                }
                depth += 1;
            }
            IrOp::GlobalSet(idx) => {
                let gaddr = GLOBALS_BASE + (*idx as u16) * 8;
                let w = module.globals[*idx as usize].width;
                let [g0l, g0h] = gaddr.to_le_bytes();
                let [g2l, g2h] = (gaddr + 2).to_le_bytes();
                emit_lda_abs_x(rb, 0);
                rb.emit(&[0x8D, g0l, g0h]);
                emit_lda_abs_x(rb, 2);
                rb.emit(&[0x8D, g2l, g2h]);
                if w == ValWidth::B64 {
                    let [g4l, g4h] = (gaddr + 4).to_le_bytes();
                    let [g6l, g6h] = (gaddr + 6).to_le_bytes();
                    emit_lda_abs_x(rb, 4);
                    rb.emit(&[0x8D, g4l, g4h]);
                    emit_lda_abs_x(rb, 6);
                    rb.emit(&[0x8D, g6l, g6h]);
                }
                emit_add_x(rb, 8);
                depth -= 1;
            }

            // Loads (pop 1 addr, push 1 value -> net depth 0)
            IrOp::I32Load(off) | IrOp::I64Load32U(off) => {
                emit_mem_op(rb, *off, intr.i32_load_0, intr.i32_load_off);
            }
            IrOp::I64Load(off) => emit_mem_op(rb, *off, intr.i64_load_0, intr.i64_load_off),
            IrOp::I32Load8U(off) | IrOp::I64Load8U(off) => {
                emit_mem_op(rb, *off, intr.load8u_0, intr.load8u_off);
            }
            IrOp::I32Load8S(off) => emit_mem_op(rb, *off, intr.load8s_0, intr.load8s_off),
            IrOp::I64Load8S(off) => emit_mem_op(rb, *off, intr.i64_load8s_0, intr.i64_load8s_off),
            IrOp::I32Load16U(off) | IrOp::I64Load16U(off) => {
                emit_mem_op(rb, *off, intr.load16u_0, intr.load16u_off);
            }
            IrOp::I32Load16S(off) => emit_mem_op(rb, *off, intr.load16s_0, intr.load16s_off),
            IrOp::I64Load16S(off) => {
                emit_mem_op(rb, *off, intr.i64_load16s_0, intr.i64_load16s_off);
            }
            IrOp::I64Load32S(off) => {
                emit_mem_op(rb, *off, intr.i64_load32s_0, intr.i64_load32s_off);
            }

            // Stores (pop 2 -> net depth -2)
            IrOp::I32Store(off) | IrOp::I64Store32(off) => {
                emit_mem_op(rb, *off, intr.i32_store_0, intr.i32_store_off);
                depth -= 2;
            }
            IrOp::I64Store(off) => {
                emit_mem_op(rb, *off, intr.i64_store_0, intr.i64_store_off);
                depth -= 2;
            }
            IrOp::I32Store8(off) | IrOp::I64Store8(off) => {
                emit_mem_op(rb, *off, intr.store8_0, intr.store8_off);
                depth -= 2;
            }
            IrOp::I32Store16(off) | IrOp::I64Store16(off) => {
                emit_mem_op(rb, *off, intr.store16_0, intr.store16_off);
                depth -= 2;
            }

            IrOp::MemorySize => {
                emit_jsl(rb, intr.memory_size);
                depth += 1;
            }
            IrOp::MemoryGrow => emit_jsl(rb, intr.memory_grow),
            IrOp::MemoryCopy => {
                emit_jsl(rb, intr.memory_copy);
                depth -= 3;
            }
            IrOp::MemoryFill => {
                emit_jsl(rb, intr.memory_fill);
                depth -= 3;
            }

            IrOp::I32Const(v) => {
                let u = *v as u32;
                emit_add_x(rb, -8);
                let lo = (u & 0xFFFF) as u16;
                let hi = (u >> 16) as u16;
                if lo == 0 {
                    emit_stz_abs_x(rb, 0);
                } else {
                    emit_lda_imm16(rb, lo);
                    emit_sta_abs_x(rb, 0);
                }
                if hi == 0 {
                    emit_stz_abs_x(rb, 2);
                } else {
                    emit_lda_imm16(rb, hi);
                    emit_sta_abs_x(rb, 2);
                }
                depth += 1;
            }
            IrOp::I64Const(v) => {
                let u = *v as u64;
                emit_add_x(rb, -8);
                for w in 0..4u16 {
                    let word = ((u >> (w * 16)) & 0xFFFF) as u16;
                    if word == 0 {
                        emit_stz_abs_x(rb, w * 2);
                    } else {
                        emit_lda_imm16(rb, word);
                        emit_sta_abs_x(rb, w * 2);
                    }
                }
                depth += 1;
            }

            // Unary ops (depth unchanged)
            IrOp::I32Eqz => emit_jsl(rb, intr.i32_eqz),
            IrOp::I32Clz => emit_jsl(rb, intr.i32_clz),
            IrOp::I32Ctz => emit_jsl(rb, intr.i32_ctz),
            IrOp::I32Popcnt => emit_jsl(rb, intr.i32_popcnt),
            IrOp::I64Eqz => emit_jsl(rb, intr.i64_eqz),
            IrOp::I64Clz => emit_jsl(rb, intr.i64_clz),
            IrOp::I64Ctz => emit_jsl(rb, intr.i64_ctz),
            IrOp::I64Popcnt => emit_jsl(rb, intr.i64_popcnt),
            IrOp::I32WrapI64 => {
                emit_stz_abs_x(rb, 4);
                emit_stz_abs_x(rb, 6);
            }
            IrOp::I64ExtendI32S => emit_jsl(rb, intr.i64_extend_i32_s),
            IrOp::I64ExtendI32U => emit_jsl(rb, intr.i64_extend_i32_u),
            IrOp::I32Extend8S => emit_jsl(rb, intr.i32_extend8_s),
            IrOp::I32Extend16S => emit_jsl(rb, intr.i32_extend16_s),
            IrOp::I64Extend8S => emit_jsl(rb, intr.i64_extend8_s),
            IrOp::I64Extend16S => emit_jsl(rb, intr.i64_extend16_s),
            IrOp::I64Extend32S => emit_jsl(rb, intr.i64_extend32_s),
            IrOp::F32Neg => {
                emit_lda_abs_x(rb, 2);
                rb.emit(&[0x49, 0x00, 0x80]);
                emit_sta_abs_x(rb, 2);
            }
            IrOp::F32Abs => {
                emit_lda_abs_x(rb, 2);
                rb.emit(&[0x29, 0xFF, 0x7F]);
                emit_sta_abs_x(rb, 2);
            }
            IrOp::F64Neg => {
                emit_lda_abs_x(rb, 6);
                rb.emit(&[0x49, 0x00, 0x80]);
                emit_sta_abs_x(rb, 6);
            }
            IrOp::F64Abs => {
                emit_lda_abs_x(rb, 6);
                rb.emit(&[0x29, 0xFF, 0x7F]);
                emit_sta_abs_x(rb, 6);
            }
            IrOp::DeadFloatUnary => {
                for w in [0u16, 2, 4, 6] {
                    emit_stz_abs_x(rb, w);
                }
            }

            // Binary ops (pop 2, push 1 -> depth -= 1)
            IrOp::I32Add => {
                emit_jsl(rb, intr.i32_add);
                depth -= 1;
            }
            IrOp::I32Sub => {
                emit_jsl(rb, intr.i32_sub);
                depth -= 1;
            }
            IrOp::I32Mul => {
                emit_jsl(rb, intr.i32_mul);
                depth -= 1;
            }
            IrOp::I32DivS => {
                emit_jsl(rb, intr.i32_div_s);
                depth -= 1;
            }
            IrOp::I32DivU => {
                emit_jsl(rb, intr.i32_div_u);
                depth -= 1;
            }
            IrOp::I32RemS => {
                emit_jsl(rb, intr.i32_rem_s);
                depth -= 1;
            }
            IrOp::I32RemU => {
                emit_jsl(rb, intr.i32_rem_u);
                depth -= 1;
            }
            IrOp::I32And => {
                emit_jsl(rb, intr.i32_and);
                depth -= 1;
            }
            IrOp::I32Or => {
                emit_jsl(rb, intr.i32_or);
                depth -= 1;
            }
            IrOp::I32Xor => {
                emit_jsl(rb, intr.i32_xor);
                depth -= 1;
            }
            IrOp::I32Shl => {
                emit_jsl(rb, intr.i32_shl);
                depth -= 1;
            }
            IrOp::I32ShrS => {
                emit_jsl(rb, intr.i32_shr_s);
                depth -= 1;
            }
            IrOp::I32ShrU => {
                emit_jsl(rb, intr.i32_shr_u);
                depth -= 1;
            }
            IrOp::I32Rotl => {
                emit_jsl(rb, intr.i32_rotl);
                depth -= 1;
            }
            IrOp::I32Rotr => {
                emit_jsl(rb, intr.i32_rotr);
                depth -= 1;
            }
            IrOp::I32Eq => {
                emit_jsl(rb, intr.i32_eq);
                depth -= 1;
            }
            IrOp::I32Ne => {
                emit_jsl(rb, intr.i32_ne);
                depth -= 1;
            }
            IrOp::I32LtS => {
                emit_jsl(rb, intr.i32_lt_s);
                depth -= 1;
            }
            IrOp::I32LtU => {
                emit_jsl(rb, intr.i32_lt_u);
                depth -= 1;
            }
            IrOp::I32GtS => {
                emit_jsl(rb, intr.i32_gt_s);
                depth -= 1;
            }
            IrOp::I32GtU => {
                emit_jsl(rb, intr.i32_gt_u);
                depth -= 1;
            }
            IrOp::I32LeS => {
                emit_jsl(rb, intr.i32_le_s);
                depth -= 1;
            }
            IrOp::I32LeU => {
                emit_jsl(rb, intr.i32_le_u);
                depth -= 1;
            }
            IrOp::I32GeS => {
                emit_jsl(rb, intr.i32_ge_s);
                depth -= 1;
            }
            IrOp::I32GeU => {
                emit_jsl(rb, intr.i32_ge_u);
                depth -= 1;
            }

            IrOp::I64Add => {
                emit_jsl(rb, intr.i64_add);
                depth -= 1;
            }
            IrOp::I64Sub => {
                emit_jsl(rb, intr.i64_sub);
                depth -= 1;
            }
            IrOp::I64Mul => {
                emit_jsl(rb, intr.i64_mul);
                depth -= 1;
            }
            IrOp::I64DivS => {
                emit_jsl(rb, intr.i64_div_s);
                depth -= 1;
            }
            IrOp::I64DivU => {
                emit_jsl(rb, intr.i64_div_u);
                depth -= 1;
            }
            IrOp::I64RemS => {
                emit_jsl(rb, intr.i64_rem_s);
                depth -= 1;
            }
            IrOp::I64RemU => {
                emit_jsl(rb, intr.i64_rem_u);
                depth -= 1;
            }
            IrOp::I64And => {
                emit_jsl(rb, intr.i64_and);
                depth -= 1;
            }
            IrOp::I64Or => {
                emit_jsl(rb, intr.i64_or);
                depth -= 1;
            }
            IrOp::I64Xor => {
                emit_jsl(rb, intr.i64_xor);
                depth -= 1;
            }
            IrOp::I64Shl => {
                emit_jsl(rb, intr.i64_shl);
                depth -= 1;
            }
            IrOp::I64ShrS => {
                emit_jsl(rb, intr.i64_shr_s);
                depth -= 1;
            }
            IrOp::I64ShrU => {
                emit_jsl(rb, intr.i64_shr_u);
                depth -= 1;
            }
            IrOp::I64Rotl => {
                emit_jsl(rb, intr.i64_rotl);
                depth -= 1;
            }
            IrOp::I64Rotr => {
                emit_jsl(rb, intr.i64_rotr);
                depth -= 1;
            }
            IrOp::I64Eq => {
                emit_jsl(rb, intr.i64_eq);
                depth -= 1;
            }
            IrOp::I64Ne => {
                emit_jsl(rb, intr.i64_ne);
                depth -= 1;
            }
            IrOp::I64LtS => {
                emit_jsl(rb, intr.i64_lt_s);
                depth -= 1;
            }
            IrOp::I64LtU => {
                emit_jsl(rb, intr.i64_lt_u);
                depth -= 1;
            }
            IrOp::I64GtS => {
                emit_jsl(rb, intr.i64_gt_s);
                depth -= 1;
            }
            IrOp::I64GtU => {
                emit_jsl(rb, intr.i64_gt_u);
                depth -= 1;
            }
            IrOp::I64LeS => {
                emit_jsl(rb, intr.i64_le_s);
                depth -= 1;
            }
            IrOp::I64LeU => {
                emit_jsl(rb, intr.i64_le_u);
                depth -= 1;
            }
            IrOp::I64GeS => {
                emit_jsl(rb, intr.i64_ge_s);
                depth -= 1;
            }
            IrOp::I64GeU => {
                emit_jsl(rb, intr.i64_ge_u);
                depth -= 1;
            }

            IrOp::DeadFloatBinaryToFloat | IrOp::DeadFloatBinaryToI32 => {
                emit_add_x(rb, 8);
                for w in [0u16, 2, 4, 6] {
                    emit_stz_abs_x(rb, w);
                }
                depth -= 1;
            }
        }
    }
    Ok(())
}
