//! WebAssembly-to-Sharp-SM83 native Ahead-Of-Time compiler and MBC5 `.gb` cartridge linker.

use crate::header::{CgbMode, HeaderSpec, RAM_BANK_BYTES, RAM_BYTES, stamp_cartridge_header};
use crate::sm83_asm::{Cond, Reg16, Sm83Asm};
use crate::sm83_runtime::{
    BANK1_DATA_DIR_ADDR, BANK1_FUNC_DIR_ADDR, BANK1_TABLE_DIR_ADDR, Bank0Symbols, BootMode, MemOp,
    RuntimeInit, SaveFns, VmOp, WRAM_TEST_RESULT, build_bank0,
};
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
use wasmparser::{
    BlockType, CompositeInnerType, ConstExpr, DataKind, ElementItems, ElementKind, ExternalKind,
    FunctionBody, Operator, Parser, Payload, ValType,
};

const PAGE_BYTES: usize = 64 * 1024;
/// The most memory a game can have, in WebAssembly pages.
const MAX_PAGES: u8 = (RAM_BYTES / PAGE_BYTES) as u8;

/// The bank of cartridge RAM with the saves of a game that has any. It is the end of the first page of the game's
/// memory: above its data and stack, which `link_saves` checks, and below the pages that its allocator asks for.
pub const SAVE_BANK: usize = PAGE_BYTES / RAM_BANK_BYTES - 1;

#[derive(Clone, Debug)]
struct FuncSig {
    params: u16,
    /// Which parameters are 8 bytes.
    wide_params: Vec<bool>,
    results: u16,
}

#[derive(Clone, Debug)]
struct DataSegment {
    offset: u32,
    bytes: Vec<u8>,
}

struct ParsedModule<'a> {
    types: Vec<FuncSig>,
    func_types: Vec<u32>,
    table: Vec<u16>,
    initial_pages: u8,
    max_pages: u8,
    /// Where the memory that the linker laid out ends, if the module says so.
    heap_base: Option<u64>,
    globals: Vec<(u16, u64)>,
    exports: BTreeMap<String, u16>,
    start_fn: Option<u16>,
    data_segments: Vec<DataSegment>,
    bodies: Vec<FunctionBody<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CodeLabel(usize);

#[derive(Clone, Copy, Debug)]
struct JumpFixup {
    bank_idx: usize,
    offset: usize,
    target: CodeLabel,
}

/// Multi-bank SM83 code buffer spanning MBC5 ROM banks `start_bank..` (`0x4000..0x7FFF` each).
struct CodeStream {
    start_bank: u16,
    banks: Vec<Vec<u8>>,
    labels: Vec<Option<(u16, u16)>>,
    fixups: Vec<JumpFixup>,
    far_jump_addr: u16,
    next_bank_addr: u16,
}

impl CodeStream {
    fn new(start_bank: u16, far_jump_addr: u16, next_bank_addr: u16) -> CodeStream {
        CodeStream {
            start_bank,
            banks: vec![Vec::with_capacity(0x4000)],
            labels: Vec::new(),
            fixups: Vec::new(),
            far_jump_addr,
            next_bank_addr,
        }
    }

    fn cur_bank_idx(&self) -> usize {
        self.banks.len() - 1
    }

    fn cur_rom_bank(&self) -> u16 {
        self.start_bank + (self.cur_bank_idx() as u16)
    }

    fn cur_addr(&self) -> u16 {
        0x4000 + (self.banks[self.cur_bank_idx()].len() as u16)
    }

    fn label(&mut self) -> CodeLabel {
        let id = self.labels.len();
        self.labels.push(None);
        CodeLabel(id)
    }

    fn bind(&mut self, lbl: CodeLabel) {
        self.labels[lbl.0] = Some((self.cur_rom_bank(), self.cur_addr()));
    }

    /// Ensures `needed` contiguous bytes fit in the current 16 KiB ROM bank (leaving 3 bytes for the jump to the next one).
    fn ensure_room(&mut self, needed: usize) -> Result<()> {
        ensure!(
            needed + 16 <= 0x4000,
            "single SM83 instruction sequence ({needed} bytes) exceeds 16 KiB ROM bank"
        );
        let cur_len = self.banks[self.cur_bank_idx()].len();
        if cur_len + needed + 3 > 0x4000 {
            ensure!(
                self.cur_rom_bank() + 1 < 512,
                "compiled Game Boy ROM exceeded 512 MBC5 banks (8 MiB)"
            );
            let [lo, hi] = self.next_bank_addr.to_le_bytes();
            self.push_bytes(&[0xC3, lo, hi]); // JP next_bank
            self.banks.push(Vec::with_capacity(0x4000));
        }
        Ok(())
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        let idx = self.cur_bank_idx();
        self.banks[idx].extend_from_slice(bytes);
    }

    /// Emits a 9-byte branch slot (`JP addr + NOP*6` if intra-bank, or `LD BC, bank; LD HL, addr; JP far_jump` if cross-bank).
    fn emit_jump(&mut self, target: CodeLabel) -> Result<()> {
        self.ensure_room(9)?;
        let bank_idx = self.cur_bank_idx();
        let offset = self.banks[bank_idx].len();
        self.push_bytes(&[0x00; 9]);
        self.fixups.push(JumpFixup {
            bank_idx,
            offset,
            target,
        });
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<Vec<u8>>> {
        for fix in &self.fixups {
            let Some((target_bank, target_addr)) = self.labels[fix.target.0] else {
                bail!("unbound Wasm control-flow label #{}", fix.target.0);
            };
            let src_bank = self.start_bank + (fix.bank_idx as u16);
            let slot = &mut self.banks[fix.bank_idx][fix.offset..fix.offset + 9];
            if target_bank == src_bank {
                // Fast 3-byte intra-bank `JP target_addr`
                slot[0] = 0xC3;
                slot[1..3].copy_from_slice(&target_addr.to_le_bytes());
                slot[3..9].fill(0x00);
            } else {
                // Cross-bank 9-byte `LD BC, target_bank; LD HL, target_addr; JP far_jump`
                slot[0] = 0x01;
                slot[1..3].copy_from_slice(&target_bank.to_le_bytes());
                slot[3] = 0x21;
                slot[4..6].copy_from_slice(&target_addr.to_le_bytes());
                slot[6] = 0xC3;
                slot[7..9].copy_from_slice(&self.far_jump_addr.to_le_bytes());
            }
        }
        for bank in &mut self.banks {
            bank.resize(0x4000, 0x00);
        }
        Ok(self.banks)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CtrlKind {
    Function,
    Block,
    Loop,
    If {
        else_label: CodeLabel,
        has_else: bool,
    },
}

#[derive(Clone, Copy, Debug)]
struct CtrlFrame {
    kind: CtrlKind,
    param_arity: u16,
    result_arity: u16,
    entry_height: u16,
    label: CodeLabel,
    unreachable: bool,
}

impl CtrlFrame {
    const fn branch_arity(&self) -> u16 {
        match self.kind {
            CtrlKind::Loop => self.param_arity,
            CtrlKind::Function | CtrlKind::Block | CtrlKind::If { .. } => self.result_arity,
        }
    }
}

/// Compiles a standalone `.wasm` module exporting `gb_step` (and optional `gb_boot`) into a checksum-valid `.gb` ROM.
pub fn compile_game_wasm_to_gb(wasm: &[u8], header: &HeaderSpec<'_>) -> Result<Vec<u8>> {
    let parsed = parse_wasm(wasm)?;
    let step_fn = *parsed
        .exports
        .get("gb_step")
        .context("Wasm module does not export `gb_step`")?;
    let boot_fn = parsed.exports.get("gb_boot").copied();
    let mode = BootMode::GameLoop {
        start_fn: parsed.start_fn,
        boot_fn,
        step_fn,
    };
    let (rom, _) = link_cartridge(&parsed, mode, header)?;
    Ok(rom)
}

/// Compiles a `.wasm` module into a headless test `.gb` ROM that invokes `func_name(arg)` once and stores the `u32` result at `WRAM_TEST_RESULT`.
pub fn compile_test_rom(wasm: &[u8], func_name: &str, arg: u32) -> Result<(Vec<u8>, u16, usize)> {
    let parsed = parse_wasm(wasm)?;
    let func_id = *parsed
        .exports
        .get(func_name)
        .with_context(|| format!("Wasm module does not export {func_name:?}"))?;
    let mode = BootMode::SingleTestCall {
        start_fn: parsed.start_fn,
        func_id,
        arg,
    };
    let spec = HeaderSpec {
        title: "WASM TEST",
        cgb: CgbMode::Compatible,
        version: 0,
    };
    let (rom, syms) = link_cartridge(&parsed, mode, &spec)?;
    Ok((rom, syms.done_pc, usize::from(WRAM_TEST_RESULT - 0xC000)))
}

fn parse_wasm(wasm: &[u8]) -> Result<ParsedModule<'_>> {
    let mut types = Vec::new();
    let mut func_types = Vec::new();
    let mut table = Vec::new();
    let mut initial_pages = 1u8;
    let mut max_pages = MAX_PAGES;
    let mut globals = Vec::new();
    let mut exports = BTreeMap::new();
    let mut heap_base = None;
    let mut start_fn = None;
    let mut data_segments = Vec::new();
    let mut bodies = Vec::new();

    for payload in Parser::new(0).parse_all(wasm) {
        match payload.context("invalid WebAssembly binary")? {
            Payload::TypeSection(reader) => {
                for rec_group in reader {
                    let rec_group = rec_group?;
                    for sub in rec_group.into_types() {
                        match sub.composite_type.inner {
                            CompositeInnerType::Func(f) => {
                                for ty in f.params().iter().chain(f.results().iter()) {
                                    ensure!(
                                        matches!(ty, ValType::I32 | ValType::I64),
                                        "Game Boy AOT supports integer Wasm types only, found {ty:?}"
                                    );
                                }
                                ensure!(
                                    f.results().len() <= 1,
                                    "multi-value returns (>1) are unsupported"
                                );
                                types.push(FuncSig {
                                    params: f.params().len() as u16,
                                    wide_params: f
                                        .params()
                                        .iter()
                                        .map(|&ty| ty == ValType::I64)
                                        .collect(),
                                    results: f.results().len() as u16,
                                });
                            }
                            other => bail!("unsupported composite type {other:?}"),
                        }
                    }
                }
            }
            Payload::ImportSection(reader) => {
                if let Some(imp) = reader.into_iter().next() {
                    let imp = imp?;
                    bail!(
                        "Game Boy cartridge cannot link external Wasm host import `{}::{}`",
                        imp.module,
                        imp.name
                    );
                }
            }
            Payload::FunctionSection(reader) => {
                for ty_idx in reader {
                    func_types.push(ty_idx?);
                }
            }
            Payload::TableSection(reader) => {
                for tbl in reader {
                    let tbl = tbl?;
                    let initial = usize::try_from(tbl.ty.initial).unwrap_or(2048).min(2048);
                    table.resize(initial, 0xFFFF);
                }
            }
            Payload::MemorySection(reader) => {
                for mem in reader {
                    let mem = mem?;
                    ensure!(
                        mem.initial <= u64::from(MAX_PAGES),
                        "the game needs {} KiB of memory for its data and stack, and a Game Boy cartridge has {} KiB",
                        mem.initial * 64,
                        RAM_BYTES / 1024
                    );
                    initial_pages = (mem.initial as u8).max(1);
                    max_pages = mem
                        .maximum
                        .map_or(MAX_PAGES, |most| most.min(u64::from(MAX_PAGES)) as u8);
                    max_pages = max_pages.max(initial_pages);
                }
            }
            Payload::GlobalSection(reader) => {
                for (idx, glob) in reader.into_iter().enumerate() {
                    let glob = glob?;
                    ensure!(
                        idx < 64,
                        "Wasm module declares more than 64 globals ({idx})"
                    );
                    let val = eval_const_expr(&glob.init_expr, &globals)?;
                    globals.push((idx as u16, val));
                }
            }
            Payload::ExportSection(reader) => {
                for exp in reader {
                    let exp = exp?;
                    if exp.kind == ExternalKind::Func {
                        exports.insert(exp.name.to_string(), exp.index as u16);
                    }
                    if exp.kind == ExternalKind::Global && exp.name == "__heap_base" {
                        heap_base = globals.get(exp.index as usize).map(|&(_, base)| base);
                    }
                }
            }
            Payload::StartSection { func, .. } => {
                start_fn = Some(func as u16);
            }
            Payload::ElementSection(reader) => {
                for elem in reader {
                    let elem = elem?;
                    if let ElementKind::Active { offset_expr, .. } = elem.kind {
                        let base = eval_const_expr(&offset_expr, &globals)? as usize;
                        match elem.items {
                            ElementItems::Functions(items) => {
                                for (i, f) in items.into_iter().enumerate() {
                                    let fid = f? as u16;
                                    if base + i >= table.len() {
                                        table.resize(base + i + 1, 0xFFFF);
                                    }
                                    table[base + i] = fid;
                                }
                            }
                            ElementItems::Expressions(_, exprs) => {
                                for (i, expr) in exprs.into_iter().enumerate() {
                                    let expr = expr?;
                                    if let Some(fid) = eval_funcref_expr(&expr)? {
                                        if base + i >= table.len() {
                                            table.resize(base + i + 1, 0xFFFF);
                                        }
                                        table[base + i] = fid;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Payload::DataSection(reader) => {
                for seg in reader {
                    let seg = seg?;
                    if let DataKind::Active { offset_expr, .. } = seg.kind {
                        let offset = eval_const_expr(&offset_expr, &globals)? as u32;
                        ensure!(
                            offset as usize + seg.data.len()
                                <= usize::from(initial_pages) * PAGE_BYTES,
                            "Wasm data segment at {offset} ({} bytes) is outside the game's memory",
                            seg.data.len()
                        );
                        if !seg.data.is_empty() {
                            data_segments.push(DataSegment {
                                offset,
                                bytes: seg.data.to_vec(),
                            });
                        }
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                bodies.push(body);
            }
            _ => {}
        }
    }

    ensure!(
        func_types.len() == bodies.len(),
        "Wasm function count ({}) does not match body count ({})",
        func_types.len(),
        bodies.len()
    );
    ensure!(
        func_types.len() <= 2048,
        "Wasm module has {} functions (Bank-1 directory max is 2048)",
        func_types.len()
    );
    ensure!(
        table.len() <= 2048,
        "Wasm indirect table has {} entries (max 2048)",
        table.len()
    );

    Ok(ParsedModule {
        types,
        func_types,
        table,
        initial_pages,
        max_pages,
        heap_base,
        globals,
        exports,
        start_fn,
        data_segments,
        bodies,
    })
}

fn eval_const_expr(expr: &ConstExpr<'_>, globals: &[(u16, u64)]) -> Result<u64> {
    let mut reader = expr.get_operators_reader();
    let val = match reader.read()? {
        Operator::I32Const { value } => u64::from(value as u32),
        Operator::I64Const { value } => value as u64,
        Operator::GlobalGet { global_index } => globals
            .iter()
            .find(|(idx, _)| *idx == (global_index as u16))
            .map(|(_, v)| *v)
            .context("const expr references unknown global")?,
        other => bail!("unsupported Wasm const expression operator {other:?}"),
    };
    Ok(val)
}

fn eval_funcref_expr(expr: &ConstExpr<'_>) -> Result<Option<u16>> {
    let mut reader = expr.get_operators_reader();
    match reader.read()? {
        Operator::RefFunc { function_index } => Ok(Some(function_index as u16)),
        Operator::RefNull { .. } => Ok(None),
        other => bail!("unsupported element expression {other:?}"),
    }
}

/// The save functions of a game that has any, after checking that its memory leaves `SAVE_BANK` alone.
fn link_saves(module: &ParsedModule<'_>) -> Result<Option<SaveFns>> {
    let export = |name: &str| module.exports.get(name).copied();
    let Some(copy_at) = export("gb_saves") else {
        return Ok(None);
    };
    let changed = export("gb_saves_changed").context("the game exports no `gb_saves_changed`")?;
    let used = module
        .heap_base
        .context("a game with saves has to export `__heap_base`")?;
    ensure!(
        used <= (SAVE_BANK * RAM_BANK_BYTES) as u64 && module.initial_pages == 1,
        "the game's data and stack take {used} bytes, and a game with saves has {} KiB for them",
        SAVE_BANK * RAM_BANK_BYTES / 1024
    );
    Ok(Some(SaveFns { copy_at, changed }))
}

fn link_cartridge(
    module: &ParsedModule<'_>,
    mode: BootMode,
    header: &HeaderSpec<'_>,
) -> Result<(Vec<u8>, Bank0Symbols)> {
    let init = RuntimeInit {
        initial_pages: module.initial_pages,
        max_pages: module.max_pages,
        saves: link_saves(module)?,
        globals: &module.globals,
        mode,
    };
    let (bank0, syms) = build_bank0(&init)?;

    // Compile all Wasm function bodies into switchable ROM banks starting at Bank 2
    let mut code = CodeStream::new(2, syms.far_jump, syms.next_bank);
    let mut func_entries: Vec<(u16, u16)> = Vec::with_capacity(module.bodies.len());

    for (func_idx, body) in module.bodies.iter().enumerate() {
        let sig = &module.types[module.func_types[func_idx] as usize];
        // Ensure prologue fits cleanly at start of function entry
        code.ensure_room(16)?;
        let entry = (code.cur_rom_bank(), code.cur_addr());
        func_entries.push(entry);
        compile_function(func_idx, sig, body, module, &syms, &mut code)?;
    }
    let code_banks = code.finish()?;

    // Pack active data segments into data ROM banks right after `code_banks`
    let data_start_bank = 2 + (code_banks.len() as u16);
    let mut data_banks: Vec<Vec<u8>> = Vec::new();
    let mut data_records: Vec<(u32, u16, u16, u16)> = Vec::new();

    for seg in &module.data_segments {
        let mut pos = 0usize;
        while pos < seg.bytes.len() {
            if data_banks.is_empty() || data_banks.last().unwrap().len() >= 0x4000 {
                data_banks.push(Vec::with_capacity(0x4000));
            }
            let b_idx = data_banks.len() - 1;
            let room = 0x4000 - data_banks[b_idx].len();
            let ram_dst = seg.offset + (pos as u32);
            let sram_bank_room = 0x2000 - ((ram_dst as usize) & 0x1FFF);
            let take = (seg.bytes.len() - pos)
                .min(room)
                .min(sram_bank_room)
                .min(4096);
            let rom_bank = data_start_bank + (b_idx as u16);
            let rom_addr = 0x4000 + (data_banks[b_idx].len() as u16);
            data_banks[b_idx].extend_from_slice(&seg.bytes[pos..pos + take]);
            data_records.push((ram_dst, rom_bank, rom_addr, take as u16));
            pos += take;
        }
    }
    for db in &mut data_banks {
        db.resize(0x4000, 0x00);
    }

    ensure!(
        data_records.len() <= 400,
        "too many active data segment chunks ({}, max 400)",
        data_records.len()
    );

    // Build Bank 1: Function Directory (`0x4000`), Indirect Table (`0x6000`), Data Directory (`0x7000`)
    let mut bank1 = vec![0u8; 0x4000];
    for (i, &(f_bank, f_addr)) in func_entries.iter().enumerate() {
        let off = usize::from(BANK1_FUNC_DIR_ADDR - 0x4000) + i * 4;
        bank1[off..off + 2].copy_from_slice(&f_bank.to_le_bytes());
        bank1[off + 2..off + 4].copy_from_slice(&f_addr.to_le_bytes());
    }
    let tbl_base = usize::from(BANK1_TABLE_DIR_ADDR - 0x4000);
    bank1[tbl_base..tbl_base + 4096].fill(0xFF);
    for (i, &fid) in module.table.iter().enumerate() {
        let off = tbl_base + i * 2;
        bank1[off..off + 2].copy_from_slice(&fid.to_le_bytes());
    }
    let data_base = usize::from(BANK1_DATA_DIR_ADDR - 0x4000);
    let rec_count = data_records.len() as u16;
    bank1[data_base..data_base + 2].copy_from_slice(&rec_count.to_le_bytes());
    for (i, &(ram_dst, r_bank, r_addr, r_len)) in data_records.iter().enumerate() {
        let off = data_base + 2 + i * 10;
        bank1[off..off + 4].copy_from_slice(&ram_dst.to_le_bytes());
        bank1[off + 4..off + 6].copy_from_slice(&r_bank.to_le_bytes());
        bank1[off + 6..off + 8].copy_from_slice(&r_addr.to_le_bytes());
        bank1[off + 8..off + 10].copy_from_slice(&r_len.to_le_bytes());
    }

    // Assemble power-of-two cartridge ROM image (>= 2 banks = 32 KiB)
    let used_banks = 2 + code_banks.len() + data_banks.len();
    let total_banks = used_banks.next_power_of_two().max(2);
    ensure!(
        total_banks <= 512,
        "Game Boy ROM requires {total_banks} banks, exceeding MBC5 512-bank (8 MiB) maximum"
    );

    let mut rom = Vec::with_capacity(total_banks * 0x4000);
    rom.extend_from_slice(&bank0);
    rom.extend_from_slice(&bank1);
    for cb in &code_banks {
        rom.extend_from_slice(cb);
    }
    for db in &data_banks {
        rom.extend_from_slice(db);
    }
    rom.resize(total_banks * 0x4000, 0x00);

    stamp_cartridge_header(&mut rom, header)?;
    Ok((rom, syms))
}

#[allow(clippy::too_many_lines)]
fn compile_function(
    func_idx: usize,
    sig: &FuncSig,
    body: &FunctionBody<'_>,
    module: &ParsedModule<'_>,
    syms: &Bank0Symbols,
    code: &mut CodeStream,
) -> Result<()> {
    let params = &module.types[module.func_types[func_idx] as usize].wide_params;
    let mut wide_locals = params.clone();
    let mut extra_locals = 0u32;
    for decl in body.get_locals_reader()? {
        let (count, ty) = decl?;
        ensure!(
            matches!(ty, ValType::I32 | ValType::I64),
            "function #{func_idx} uses non-integer local {ty:?}"
        );
        extra_locals = extra_locals.saturating_add(count);
        ensure!(
            extra_locals <= 512,
            "function #{func_idx} declares {extra_locals} locals (max 512)"
        );
        wide_locals.resize(wide_locals.len() + count as usize, ty == ValType::I64);
    }
    let total_locals = u32::from(sig.params) + extra_locals;
    ensure!(
        total_locals <= 512,
        "function #{func_idx} declares {total_locals} locals (max 512)"
    );

    let param_bytes = sig.params * 8;
    let total_bytes = (total_locals as u16) * 8;

    // Emit function prologue: `LD BC, param_bytes; LD DE, total_bytes; CALL enter_frame` (9 bytes)
    code.ensure_room(9)?;
    let mut p = Sm83Asm::new(0);
    p.ld_rr_imm16(Reg16::BC, param_bytes);
    p.ld_rr_imm16(Reg16::DE, total_bytes);
    p.call_imm16(syms.enter_frame);
    code.push_bytes(&p.finish()?);

    let func_end_label = code.label();
    let mut ctrl_stack = vec![CtrlFrame {
        kind: CtrlKind::Function,
        param_arity: 0,
        result_arity: sig.results,
        entry_height: 0,
        label: func_end_label,
        unreachable: false,
    }];
    let mut height: u16 = 0;

    let block_arity = |bt: BlockType| -> Result<(u16, u16)> {
        Ok(match bt {
            BlockType::Empty => (0, 0),
            BlockType::Type(ty) => {
                ensure!(
                    matches!(ty, ValType::I32 | ValType::I64),
                    "non-integer block result {ty:?}"
                );
                (0, 1)
            }
            BlockType::FuncType(idx) => {
                let s = module
                    .types
                    .get(idx as usize)
                    .context("block FuncType index out of bounds")?;
                (s.params, s.results)
            }
        })
    };

    // A condition that is in the `Z` flag and not on the stack. It holds when the flag is as given.
    let mut flag: Option<Cond> = None;
    let mut ops = body
        .get_operators_reader()?
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .peekable();
    while let Some(op) = ops.next() {
        let is_unreach = ctrl_stack.last().is_some_and(|f| f.unreachable);
        let takes_flag = matches!(
            op,
            Operator::I32Eqz | Operator::If { .. } | Operator::BrIf { .. } | Operator::Select
        );
        if let Some(holds) = flag.take_if(|_| !takes_flag) {
            let push = match holds {
                Cond::Z => syms.push_z,
                _ => syms.push_nz,
            };
            emit_call(code, push)?;
        }

        match op {
            Operator::Block { blockty } => {
                let (params, results) = block_arity(blockty)?;
                let entry_h = if is_unreach {
                    height
                } else {
                    height
                        .checked_sub(params)
                        .context("block stack underflow")?
                };
                let end_lbl = code.label();
                ctrl_stack.push(CtrlFrame {
                    kind: CtrlKind::Block,
                    param_arity: params,
                    result_arity: results,
                    entry_height: entry_h,
                    label: end_lbl,
                    unreachable: is_unreach,
                });
            }
            Operator::Loop { blockty } => {
                let (params, results) = block_arity(blockty)?;
                let entry_h = if is_unreach {
                    height
                } else {
                    height.checked_sub(params).context("loop stack underflow")?
                };
                let start_lbl = code.label();
                code.bind(start_lbl);
                ctrl_stack.push(CtrlFrame {
                    kind: CtrlKind::Loop,
                    param_arity: params,
                    result_arity: results,
                    entry_height: entry_h,
                    label: start_lbl,
                    unreachable: is_unreach,
                });
            }
            Operator::If { blockty } => {
                let (params, results) = block_arity(blockty)?;
                let else_lbl = code.label();
                let end_lbl = code.label();
                if !is_unreach {
                    height = height.checked_sub(1).context("if condition underflow")?;
                    let entry_h = height
                        .checked_sub(params)
                        .context("if params stack underflow")?;
                    let holds = take_condition(code, syms, &mut flag)?;
                    code.ensure_room(11)?;
                    code.push_bytes(&[jr(holds), 9]);
                    code.emit_jump(else_lbl)?;
                    ctrl_stack.push(CtrlFrame {
                        kind: CtrlKind::If {
                            else_label: else_lbl,
                            has_else: false,
                        },
                        param_arity: params,
                        result_arity: results,
                        entry_height: entry_h,
                        label: end_lbl,
                        unreachable: false,
                    });
                } else {
                    ctrl_stack.push(CtrlFrame {
                        kind: CtrlKind::If {
                            else_label: else_lbl,
                            has_else: false,
                        },
                        param_arity: params,
                        result_arity: results,
                        entry_height: height,
                        label: end_lbl,
                        unreachable: true,
                    });
                }
            }
            Operator::Else => {
                let parent_unreach = ctrl_stack
                    .len()
                    .checked_sub(2)
                    .is_some_and(|i| ctrl_stack[i].unreachable);
                let frame = ctrl_stack.last_mut().context("else without if")?;
                let CtrlKind::If {
                    else_label,
                    has_else,
                } = &mut frame.kind
                else {
                    bail!("else outside of if block");
                };
                *has_else = true;
                let else_lbl = *else_label;
                let end_lbl = frame.label;
                if !frame.unreachable {
                    emit_unwind(code, syms, height, frame.entry_height, frame.result_arity)?;
                    code.emit_jump(end_lbl)?;
                }
                code.bind(else_lbl);
                height = frame.entry_height + frame.param_arity;
                frame.unreachable = parent_unreach;
            }
            Operator::End => {
                let frame = ctrl_stack.pop().context("unbalanced end")?;
                if let CtrlKind::If {
                    else_label,
                    has_else: false,
                } = frame.kind
                {
                    if !frame.unreachable {
                        emit_unwind(code, syms, height, frame.entry_height, frame.result_arity)?;
                    }
                    code.bind(else_label);
                } else if !frame.unreachable && frame.kind != CtrlKind::Loop {
                    emit_unwind(code, syms, height, frame.entry_height, frame.result_arity)?;
                }
                if frame.kind != CtrlKind::Loop {
                    code.bind(frame.label);
                }
                if frame.kind == CtrlKind::Function {
                    code.ensure_room(4)?;
                    let target = if frame.result_arity == 0 {
                        syms.leave_frame_0
                    } else {
                        syms.leave_frame_1
                    };
                    code.push_bytes(&[0xC3, (target & 0xFF) as u8, (target >> 8) as u8]);
                }
                height = frame.entry_height + frame.result_arity;
            }
            _ if is_unreach => {
                // Unreachable polymorphic instructions after unconditional transfer need no code.
            }
            Operator::Nop => {}
            Operator::Unreachable => {
                emit_vm_op(code, syms, VmOp::Trap)?;
                ctrl_stack.last_mut().unwrap().unreachable = true;
            }
            Operator::Return => {
                let target = ctrl_stack[0];
                emit_unwind(code, syms, height, target.entry_height, target.result_arity)?;
                code.emit_jump(target.label)?;
                ctrl_stack.last_mut().unwrap().unreachable = true;
            }
            Operator::Br { relative_depth } => {
                let idx = ctrl_stack
                    .len()
                    .checked_sub(1 + (relative_depth as usize))
                    .context("br depth out of bounds")?;
                let target = ctrl_stack[idx];
                emit_unwind(
                    code,
                    syms,
                    height,
                    target.entry_height,
                    target.branch_arity(),
                )?;
                code.emit_jump(target.label)?;
                ctrl_stack.last_mut().unwrap().unreachable = true;
            }
            Operator::BrIf { relative_depth } => {
                height = height.checked_sub(1).context("br_if underflow")?;
                let idx = ctrl_stack
                    .len()
                    .checked_sub(1 + (relative_depth as usize))
                    .context("br_if depth out of bounds")?;
                let target = ctrl_stack[idx];
                let arity = target.branch_arity();
                let need_unwind = height != target.entry_height + arity;
                let branch_body_len: u8 = if need_unwind { 6 + 9 } else { 9 };
                let holds = take_condition(code, syms, &mut flag)?;
                code.ensure_room(2 + usize::from(branch_body_len))?;
                code.push_bytes(&[jr(opposite(holds)), branch_body_len]);
                if need_unwind {
                    emit_unwind_fixed6(code, syms, target.entry_height, arity);
                }
                code.emit_jump(target.label)?;
            }
            Operator::BrTable { targets } => {
                height = height.checked_sub(1).context("br_table underflow")?;
                // Pop u32 index into `DE:HL` (`DE` = high 16, `HL` = low 16)
                code.ensure_room(4)?;
                code.push_bytes(&[
                    0xCD,
                    (syms.pop_u32_to_de_hl & 0xFF) as u8,
                    (syms.pop_u32_to_de_hl >> 8) as u8,
                ]);

                // If `DE != 0`, index >= 65536 -> jump directly to default label!
                let default_arm_lbl = code.label();
                code.ensure_room(14)?;
                // `LD A, D; OR E; JR Z, +9` (`7A B3 28 09`), then 9-byte jump to `default_arm_lbl`
                code.push_bytes(&[0x7A, 0xB3, 0x28, 0x09]);
                code.emit_jump(default_arm_lbl)?;

                for (case_idx, rel) in targets.targets().enumerate() {
                    let rel = rel?;
                    let idx = ctrl_stack
                        .len()
                        .checked_sub(1 + (rel as usize))
                        .context("br_table target out of bounds")?;
                    let target = ctrl_stack[idx];
                    let arity = target.branch_arity();
                    let need_unwind = height != target.entry_height + arity;
                    let arm_len: u8 = if need_unwind { 15 } else { 9 };
                    let k = case_idx as u16;
                    let [k_lo, k_hi] = k.to_le_bytes();
                    // Check `HL == k`:
                    // `LD A, L; CP k_lo; JR NZ, +(5 + arm_len); LD A, H; CP k_hi; JR NZ, +arm_len`
                    code.ensure_room(12 + usize::from(arm_len))?;
                    code.push_bytes(&[
                        0x7D, // LD A, L
                        0xFE,
                        k_lo,
                        0x20, // JR NZ
                        5 + arm_len,
                        0x7C, // LD A, H
                        0xFE,
                        k_hi,
                        0x20, // JR NZ
                        arm_len,
                    ]);
                    if need_unwind {
                        emit_unwind_fixed6(code, syms, target.entry_height, arity);
                    }
                    code.emit_jump(target.label)?;
                }

                code.bind(default_arm_lbl);
                let def_rel = targets.default();
                let def_idx = ctrl_stack
                    .len()
                    .checked_sub(1 + (def_rel as usize))
                    .context("br_table default out of bounds")?;
                let def_target = ctrl_stack[def_idx];
                emit_unwind(
                    code,
                    syms,
                    height,
                    def_target.entry_height,
                    def_target.branch_arity(),
                )?;
                code.emit_jump(def_target.label)?;
                ctrl_stack.last_mut().unwrap().unreachable = true;
            }
            Operator::Call { function_index } => {
                let sig = module
                    .func_types
                    .get(function_index as usize)
                    .and_then(|&t| module.types.get(t as usize))
                    .context("call function_index out of bounds")?;
                height = height
                    .checked_sub(sig.params)
                    .context("call stack underflow")?
                    + sig.results;
                code.ensure_room(3)?;
                let mut buf = [0xE7u8, 0, 0]; // RST 20h
                buf[1..3].copy_from_slice(&(function_index as u16).to_le_bytes());
                code.push_bytes(&buf);
            }
            Operator::CallIndirect { type_index, .. } => {
                let sig = module
                    .types
                    .get(type_index as usize)
                    .context("call_indirect type_index out of bounds")?;
                // Pops table index (1) + `sig.params`, pushes `sig.results`
                height = height
                    .checked_sub(1 + sig.params)
                    .context("call_indirect stack underflow")?
                    + sig.results;
                code.ensure_room(3)?;
                code.push_bytes(&[
                    0xCD,
                    (syms.call_indirect & 0xFF) as u8,
                    (syms.call_indirect >> 8) as u8,
                ]);
            }
            Operator::Drop => {
                height = height.checked_sub(1).context("drop underflow")?;
                emit_vm_op(code, syms, VmOp::Drop)?;
            }
            Operator::Select => {
                height = height.checked_sub(2).context("select underflow")?;
                let select = match take_condition(code, syms, &mut flag)? {
                    Cond::Z => syms.select_z,
                    _ => syms.select_nz,
                };
                emit_call(code, select)?;
            }
            Operator::LocalGet { local_index } => {
                height += 1;
                let wide = wide_locals[local_index as usize].then_some(syms.get64);
                emit_local(code, local_index, 0xCF, wide)?; // RST 08h
            }
            Operator::LocalSet { local_index } => {
                height = height.checked_sub(1).context("local.set underflow")?;
                let wide = wide_locals[local_index as usize].then_some(syms.set64);
                emit_local(code, local_index, 0xD7, wide)?; // RST 10h
            }
            Operator::LocalTee { local_index } => {
                let wide = wide_locals[local_index as usize].then_some(syms.tee64);
                emit_local(code, local_index, 0xDF, wide)?; // RST 18h
            }
            Operator::GlobalGet { global_index } => {
                height += 1;
                let off = (global_index as u16) * 8;
                code.ensure_room(5)?;
                let [lo, hi] = off.to_le_bytes();
                code.push_bytes(&[
                    0xCD,
                    (syms.global_get & 0xFF) as u8,
                    (syms.global_get >> 8) as u8,
                    lo,
                    hi,
                ]);
            }
            Operator::GlobalSet { global_index } => {
                height = height.checked_sub(1).context("global.set underflow")?;
                let off = (global_index as u16) * 8;
                code.ensure_room(5)?;
                let [lo, hi] = off.to_le_bytes();
                code.push_bytes(&[
                    0xCD,
                    (syms.global_set & 0xFF) as u8,
                    (syms.global_set >> 8) as u8,
                    lo,
                    hi,
                ]);
            }
            Operator::I32Const { value } => {
                if let Some(next) = ops.next_if(|next| takes_constant(next)) {
                    emit_with_constant(code, syms, &next, value as u32)?;
                } else {
                    height += 1;
                    emit_push_bytes(code, &(value as u32).to_le_bytes())?;
                }
            }
            Operator::I64Const { value } => {
                let shift = match ops.peek() {
                    Some(Operator::I64Shl) => Some(syms.shl64),
                    Some(Operator::I64ShrU) => Some(syms.shr_u64),
                    Some(Operator::I64ShrS) => Some(syms.shr_s64),
                    _ => None,
                };
                if let Some(routine) = shift {
                    ops.next();
                    code.ensure_room(5)?;
                    code.push_bytes(&[0x06, value as u8 & 63]); // LD B, bits
                    emit_call(code, routine)?;
                } else {
                    height += 1;
                    emit_push_bytes(code, &(value as u64).to_le_bytes())?;
                }
            }

            // Memory Loads (pop 1, push 1 -> height unchanged)
            Operator::I32Load { memarg } => emit_mem_op(code, syms, MemOp::I32Load, memarg.offset)?,
            Operator::I64Load { memarg } => emit_mem_op(code, syms, MemOp::I64Load, memarg.offset)?,
            Operator::I32Load8S { memarg } => {
                emit_mem_op(code, syms, MemOp::I32Load8S, memarg.offset)?
            }
            Operator::I32Load8U { memarg } => {
                emit_mem_op(code, syms, MemOp::I32Load8U, memarg.offset)?
            }
            Operator::I32Load16S { memarg } => {
                emit_mem_op(code, syms, MemOp::I32Load16S, memarg.offset)?
            }
            Operator::I32Load16U { memarg } => {
                emit_mem_op(code, syms, MemOp::I32Load16U, memarg.offset)?
            }
            Operator::I64Load8S { memarg } => {
                emit_mem_op(code, syms, MemOp::I64Load8S, memarg.offset)?
            }
            Operator::I64Load8U { memarg } => {
                emit_mem_op(code, syms, MemOp::I64Load8U, memarg.offset)?
            }
            Operator::I64Load16S { memarg } => {
                emit_mem_op(code, syms, MemOp::I64Load16S, memarg.offset)?
            }
            Operator::I64Load16U { memarg } => {
                emit_mem_op(code, syms, MemOp::I64Load16U, memarg.offset)?
            }
            Operator::I64Load32S { memarg } => {
                emit_mem_op(code, syms, MemOp::I64Load32S, memarg.offset)?
            }
            Operator::I64Load32U { memarg } => {
                emit_mem_op(code, syms, MemOp::I64Load32U, memarg.offset)?
            }

            // Memory Stores (pop 2 -> height -= 2)
            Operator::I32Store { memarg } => {
                height = height.checked_sub(2).context("store underflow")?;
                emit_mem_op(code, syms, MemOp::I32Store, memarg.offset)?;
            }
            Operator::I64Store { memarg } => {
                height = height.checked_sub(2).context("store underflow")?;
                emit_mem_op(code, syms, MemOp::I64Store, memarg.offset)?;
            }
            Operator::I32Store8 { memarg } => {
                height = height.checked_sub(2).context("store underflow")?;
                emit_mem_op(code, syms, MemOp::I32Store8, memarg.offset)?;
            }
            Operator::I32Store16 { memarg } => {
                height = height.checked_sub(2).context("store underflow")?;
                emit_mem_op(code, syms, MemOp::I32Store16, memarg.offset)?;
            }
            Operator::I64Store8 { memarg } => {
                height = height.checked_sub(2).context("store underflow")?;
                emit_mem_op(code, syms, MemOp::I64Store8, memarg.offset)?;
            }
            Operator::I64Store16 { memarg } => {
                height = height.checked_sub(2).context("store underflow")?;
                emit_mem_op(code, syms, MemOp::I64Store16, memarg.offset)?;
            }
            Operator::I64Store32 { memarg } => {
                height = height.checked_sub(2).context("store underflow")?;
                emit_mem_op(code, syms, MemOp::I64Store32, memarg.offset)?;
            }

            Operator::MemorySize { .. } => {
                height += 1;
                emit_vm_op(code, syms, VmOp::MemorySize)?;
            }
            Operator::MemoryGrow { .. } => emit_vm_op(code, syms, VmOp::MemoryGrow)?,
            Operator::MemoryCopy { .. } => {
                height = height.checked_sub(3).context("memory.copy underflow")?;
                emit_vm_op(code, syms, VmOp::MemoryCopy)?;
            }
            Operator::MemoryFill { .. } => {
                height = height.checked_sub(3).context("memory.fill underflow")?;
                emit_vm_op(code, syms, VmOp::MemoryFill)?;
            }

            // Unary integer operators (pop 1, push 1 -> height unchanged)
            Operator::I32Eqz => {
                let holds = take_condition(code, syms, &mut flag)?;
                flag = Some(opposite(holds));
            }
            Operator::I64Eqz => {
                emit_vm_op(code, syms, VmOp::I64Test)?;
                flag = Some(Cond::Z);
            }
            Operator::I32Clz => emit_vm_op(code, syms, VmOp::I32Clz)?,
            Operator::I32Ctz => emit_vm_op(code, syms, VmOp::I32Ctz)?,
            Operator::I32Popcnt => emit_vm_op(code, syms, VmOp::I32Popcnt)?,
            Operator::I64Clz => emit_vm_op(code, syms, VmOp::I64Clz)?,
            Operator::I64Ctz => emit_vm_op(code, syms, VmOp::I64Ctz)?,
            Operator::I64Popcnt => emit_vm_op(code, syms, VmOp::I64Popcnt)?,
            // The low half of the slot stays where it is.
            Operator::I32WrapI64 => {}
            Operator::I64ExtendI32S => emit_vm_op(code, syms, VmOp::I64ExtendI32S)?,
            Operator::I64ExtendI32U => emit_vm_op(code, syms, VmOp::I64ExtendI32U)?,
            Operator::I32Extend8S => emit_vm_op(code, syms, VmOp::I32Extend8S)?,
            Operator::I32Extend16S => emit_vm_op(code, syms, VmOp::I32Extend16S)?,
            Operator::I64Extend8S => emit_vm_op(code, syms, VmOp::I64Extend8S)?,
            Operator::I64Extend16S => emit_vm_op(code, syms, VmOp::I64Extend16S)?,
            Operator::I64Extend32S => emit_vm_op(code, syms, VmOp::I64Extend32S)?,

            // Binary integer operators (pop 2, push 1 -> height -= 1)
            other => {
                if let Some((test, holds)) = comparison(&other) {
                    height = height.checked_sub(1).context("comparison underflow")?;
                    emit_vm_op(code, syms, test)?;
                    flag = Some(holds);
                    continue;
                }
                let vm_op = match other {
                    Operator::I32Add => VmOp::I32Add,
                    Operator::I32Sub => VmOp::I32Sub,
                    Operator::I32Mul => VmOp::I32Mul,
                    Operator::I32DivS => VmOp::I32DivS,
                    Operator::I32DivU => VmOp::I32DivU,
                    Operator::I32RemS => VmOp::I32RemS,
                    Operator::I32RemU => VmOp::I32RemU,
                    Operator::I32And => VmOp::I32And,
                    Operator::I32Or => VmOp::I32Or,
                    Operator::I32Xor => VmOp::I32Xor,
                    Operator::I32Shl => VmOp::I32Shl,
                    Operator::I32ShrS => VmOp::I32ShrS,
                    Operator::I32ShrU => VmOp::I32ShrU,
                    Operator::I32Rotl => VmOp::I32Rotl,
                    Operator::I32Rotr => VmOp::I32Rotr,
                    Operator::I64Add => VmOp::I64Add,
                    Operator::I64Sub => VmOp::I64Sub,
                    Operator::I64Mul => VmOp::I64Mul,
                    Operator::I64DivS => VmOp::I64DivS,
                    Operator::I64DivU => VmOp::I64DivU,
                    Operator::I64RemS => VmOp::I64RemS,
                    Operator::I64RemU => VmOp::I64RemU,
                    Operator::I64And => VmOp::I64And,
                    Operator::I64Or => VmOp::I64Or,
                    Operator::I64Xor => VmOp::I64Xor,
                    Operator::I64Shl => VmOp::I64Shl,
                    Operator::I64ShrS => VmOp::I64ShrS,
                    Operator::I64ShrU => VmOp::I64ShrU,
                    Operator::I64Rotl => VmOp::I64Rotl,
                    Operator::I64Rotr => VmOp::I64Rotr,
                    unsupported => bail!(
                        "unsupported WebAssembly instruction in function #{func_idx}: {unsupported:?}"
                    ),
                };
                height = height.checked_sub(1).context("binary op stack underflow")?;
                emit_vm_op(code, syms, vm_op)?;
            }
        }
    }
    Ok(())
}

fn emit_call(code: &mut CodeStream, addr: u16) -> Result<()> {
    code.ensure_room(3)?;
    let [lo, hi] = addr.to_le_bytes();
    code.push_bytes(&[0xCD, lo, hi]);
    Ok(())
}

fn emit_vm_op(code: &mut CodeStream, syms: &Bank0Symbols, op: VmOp) -> Result<()> {
    emit_call(code, syms.ops[op as usize])
}

/// `LD BC, offset`, and the one byte call for a local of 4 bytes, or else a call of `wide`.
fn emit_local(code: &mut CodeStream, index: u32, rst: u8, wide: Option<u16>) -> Result<()> {
    code.ensure_room(6)?;
    let [lo, hi] = (index as u16 * 8).to_le_bytes();
    code.push_bytes(&[0x01, lo, hi]);
    match wide {
        Some(addr) => emit_call(code, addr),
        None => {
            code.push_bytes(&[rst]);
            Ok(())
        }
    }
}

/// Pushes a slot that starts with `bytes`.
fn emit_push_bytes(code: &mut CodeStream, bytes: &[u8]) -> Result<()> {
    code.ensure_room(3 * bytes.len())?;
    code.push_bytes(&[0xF7]); // RST 30h
    for (i, &byte) in bytes.iter().enumerate() {
        if i > 0 {
            code.push_bytes(&[0x2C]); // INC L
        }
        code.push_bytes(&[0x36, byte]); // LD (HL), byte
    }
    Ok(())
}

/// The comparison to call for an operator, and what the `Z` flag is when the operator holds.
fn comparison(op: &Operator<'_>) -> Option<(VmOp, Cond)> {
    Some(match op {
        Operator::I32Eq => (VmOp::I32Ne, Cond::Z),
        Operator::I32Ne => (VmOp::I32Ne, Cond::NZ),
        Operator::I32LtS => (VmOp::I32LtS, Cond::NZ),
        Operator::I32LtU => (VmOp::I32LtU, Cond::NZ),
        Operator::I32GtS => (VmOp::I32GtS, Cond::NZ),
        Operator::I32GtU => (VmOp::I32GtU, Cond::NZ),
        Operator::I32LeS => (VmOp::I32GtS, Cond::Z),
        Operator::I32LeU => (VmOp::I32GtU, Cond::Z),
        Operator::I32GeS => (VmOp::I32LtS, Cond::Z),
        Operator::I32GeU => (VmOp::I32LtU, Cond::Z),
        Operator::I64Eq => (VmOp::I64Ne, Cond::Z),
        Operator::I64Ne => (VmOp::I64Ne, Cond::NZ),
        Operator::I64LtS => (VmOp::I64LtS, Cond::NZ),
        Operator::I64LtU => (VmOp::I64LtU, Cond::NZ),
        Operator::I64GtS => (VmOp::I64GtS, Cond::NZ),
        Operator::I64GtU => (VmOp::I64GtU, Cond::NZ),
        Operator::I64LeS => (VmOp::I64GtS, Cond::Z),
        Operator::I64LeU => (VmOp::I64GtU, Cond::Z),
        Operator::I64GeS => (VmOp::I64LtS, Cond::Z),
        Operator::I64GeU => (VmOp::I64LtU, Cond::Z),
        _ => return None,
    })
}

/// Takes a condition from the flag that a comparison left, or else from the stack. It holds when the `Z` flag is as
/// returned.
fn take_condition(
    code: &mut CodeStream,
    syms: &Bank0Symbols,
    flag: &mut Option<Cond>,
) -> Result<Cond> {
    if let Some(holds) = flag.take() {
        return Ok(holds);
    }
    emit_vm_op(code, syms, VmOp::I32Test)?;
    Ok(Cond::NZ)
}

fn opposite(cond: Cond) -> Cond {
    match cond {
        Cond::Z => Cond::NZ,
        Cond::NZ => Cond::Z,
        Cond::C => Cond::NC,
        Cond::NC => Cond::C,
    }
}

/// The opcode of `JR cond, e8`.
fn jr(cond: Cond) -> u8 {
    0x20 | ((cond as u8) << 3)
}

fn takes_constant(op: &Operator<'_>) -> bool {
    matches!(
        op,
        Operator::I32Add
            | Operator::I32Sub
            | Operator::I32And
            | Operator::I32Or
            | Operator::I32Xor
            | Operator::I32Shl
            | Operator::I32ShrU
            | Operator::I32ShrS
    )
}

/// An operator of [`takes_constant`] with `value` on the right, which works in place on the top slot.
fn emit_with_constant(
    code: &mut CodeStream,
    syms: &Bank0Symbols,
    op: &Operator<'_>,
    value: u32,
) -> Result<()> {
    let (opcode, value) = match op {
        Operator::I32Add => (0xC6, value),
        Operator::I32Sub => (0xC6, value.wrapping_neg()),
        Operator::I32And => (0xE6, value),
        Operator::I32Or => (0xF6, value),
        Operator::I32Xor => (0xEE, value),
        shift => {
            code.ensure_room(5)?;
            code.push_bytes(&[0x06, value as u8 & 31]); // LD B, bits
            return emit_call(
                code,
                match shift {
                    Operator::I32Shl => syms.shl32,
                    Operator::I32ShrU => syms.shr_u32,
                    _ => syms.shr_s32,
                },
            );
        }
    };
    code.ensure_room(17)?;
    code.push_bytes(&[0xEF]); // RST 28h
    let mut carry = false;
    for byte in value.to_le_bytes() {
        match (opcode, byte) {
            (0xC6, 0) if !carry => code.push_bytes(&[0x2C]), // INC L
            (0xC6, _) => {
                // LD A, (HL); ADD or ADC byte; LD (HL+), A
                code.push_bytes(&[0x7E, if carry { 0xCE } else { 0xC6 }, byte, 0x22]);
                carry = true;
            }
            (0xE6, 0xFF) | (0xF6 | 0xEE, 0) => code.push_bytes(&[0x2C]),
            (0xE6, 0) => code.push_bytes(&[0x36, 0, 0x2C]), // LD (HL), 0; INC L
            _ => code.push_bytes(&[0x7E, opcode, byte, 0x22]),
        }
    }
    Ok(())
}

fn emit_mem_op(code: &mut CodeStream, syms: &Bank0Symbols, op: MemOp, offset: u64) -> Result<()> {
    let offset = u32::try_from(offset).context("memory offset exceeds 32-bit Game Boy address")?;
    let (high, low) = ((offset >> 16) as u16, offset as u16);
    if usize::from(high) >= RAM_BYTES / PAGE_BYTES {
        return emit_vm_op(code, syms, VmOp::Trap);
    }
    if high != 0 {
        // Adds it to the address, which is in the top slot for a load and below the value for a store.
        code.ensure_room(11)?;
        code.push_bytes(&[0xEF, 0x7D]); // RST 28h; LD A, L
        code.push_bytes(if op >= MemOp::I32Store {
            &[0xD6, 6, 0x6F, 0x30, 1, 0x25] // SUB 6; LD L, A; JR NC, +1; DEC H
        } else {
            &[0xC6, 2, 0x6F] // ADD 2; LD L, A
        });
        code.push_bytes(&[0x34]); // INC (HL)
    }
    code.ensure_room(6)?;
    let [lo, hi] = low.to_le_bytes();
    code.push_bytes(&[0x01, lo, hi]); // LD BC, offset
    emit_call(code, syms.mem_ops[op as usize])?;
    Ok(())
}

fn emit_unwind(
    code: &mut CodeStream,
    syms: &Bank0Symbols,
    cur_height: u16,
    entry_height: u16,
    arity: u16,
) -> Result<()> {
    if cur_height == entry_height + arity {
        return Ok(());
    }
    code.ensure_room(6)?;
    emit_unwind_fixed6(code, syms, entry_height, arity);
    Ok(())
}

/// Emits an exact 6-byte SM83 sequence `LD BC, entry_bytes; CALL unwind_0/1`.
fn emit_unwind_fixed6(code: &mut CodeStream, syms: &Bank0Symbols, entry_height: u16, arity: u16) {
    let bc = entry_height * 8;
    let [bc_lo, bc_hi] = bc.to_le_bytes();
    let fn_addr = if arity == 0 {
        syms.unwind_0
    } else {
        syms.unwind_1
    };
    let [f_lo, f_hi] = fn_addr.to_le_bytes();
    code.push_bytes(&[0x01, bc_lo, bc_hi, 0xCD, f_lo, f_hi]);
}
