//! WebAssembly-to-MOS 6507 AOT compiler and Atari 2600 `3E` `.a26` cartridge packager.
//!
//! Parses an integer `#![no_std]` `.wasm` module with `wasmparser`, computes the reachable function
//! graph from module entry points and indirect call tables, lowers every Wasm control-flow and
//! `i32`/`i64`/memory operator into native 6507 machine code across 2 KB `3E` ROM banks, and links
//! the 262-scanline NTSC TIA hardware kernel into the Fixed Master Bank (`$1800..$1FFF`).

pub mod asm;
pub mod runtime;

use anyhow::{Context, Result, bail, ensure};
use runtime::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use wasmparser::{
    BlockType, ConstExpr, DataKind, ElementItems, ElementKind, ExternalKind, FuncType, Operator,
    Parser, Payload, ValType,
};

const CODE_BANK_USABLE: usize = 0x07F8; // $1000..$17F7; $17F8..$17FF holds bank-continuation trampoline

#[derive(Clone, Debug)]
struct ParsedModule<'a> {
    types: Vec<FuncType>,
    func_types: Vec<u32>,
    bodies: Vec<wasmparser::FunctionBody<'a>>,
    globals: Vec<u64>,
    table_len: usize,
    table_slots: Vec<Option<u32>>,
    data_segments: Vec<(u32, &'a [u8])>,
    exports: BTreeMap<String, u32>,
    start_func: Option<u32>,
    initial_pages: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CtrlKind {
    Function,
    Block,
    Loop,
    If { has_else: bool },
}

#[derive(Clone, Debug)]
struct CtrlFrame {
    kind: CtrlKind,
    /// Stack depth before entering this block (excluding block parameters).
    entry_depth: usize,
    /// Stack depth at block end (`entry_depth + results`).
    end_depth: usize,
    /// Number of values carried by `br` targeting this frame (`params` for `Loop`, `results` for `Block`/`If`/`Function`).
    br_arity: usize,
    /// Label jumped to by `br` targeting this frame (`loop_start` for `Loop`, `end_label` for `Block`/`If`/`Function`).
    br_label: usize,
    /// End label of the construct.
    end_label: usize,
    /// False-branch label for `If` (points to `else` body if present, or `end_label`).
    else_label: usize,
    /// Worst-case straight-line op count at entry (or `then`-branch exit after `Else`) for conservative yield insertion.
    entry_ops: u8,
    /// True once an unconditional control transfer (`br`, `return`, `unreachable`, `br_table`) made the rest polymorphic.
    unreachable: bool,
}

#[derive(Clone, Debug)]
struct FarJumpFixup {
    bank_idx: usize,
    offset_in_bank: usize,
    label_id: usize,
}

struct CodeEmitter {
    first_rom_bank: u8,
    banks: Vec<Vec<u8>>,
    labels: BTreeMap<usize, (u8, u16)>,
    fixups: Vec<FarJumpFixup>,
    next_label_id: usize,
    fx: FixedExports,
    ops_since_yield: u8,
}

impl CodeEmitter {
    fn new(first_rom_bank: u8, fx: FixedExports) -> CodeEmitter {
        CodeEmitter {
            first_rom_bank,
            banks: vec![Vec::with_capacity(2048)],
            labels: BTreeMap::new(),
            fixups: Vec::new(),
            next_label_id: 0,
            fx,
            ops_since_yield: 0,
        }
    }

    fn alloc_label(&mut self) -> usize {
        let id = self.next_label_id;
        self.next_label_id += 1;
        id
    }

    fn cur_location(&mut self, min_room: usize) -> Result<(u8, u16)> {
        self.ensure_room(min_room)?;
        let bank_idx = self.banks.len() - 1;
        let rom_bank = self
            .first_rom_bank
            .checked_add(bank_idx as u8)
            .context("compiled Wasm exceeds 255 3E ROM banks (510 KB)")?;
        let pc = 0x1000_u16 + (self.banks[bank_idx].len() as u16);
        Ok((rom_bank, pc))
    }

    fn bind_label(&mut self, id: usize) -> Result<()> {
        let loc = self.cur_location(1)?;
        self.labels.insert(id, loc);
        Ok(())
    }

    fn ensure_room(&mut self, needed: usize) -> Result<()> {
        assert!(needed <= CODE_BANK_USABLE);
        let bank_idx = self.banks.len() - 1;
        if self.banks[bank_idx].len() + needed > CODE_BANK_USABLE {
            // Pad up to 0x07F8 with `JMP $17F8` (or NOPs if < 3 bytes left) and append continuation trampoline!
            let cur_len = self.banks[bank_idx].len();
            if CODE_BANK_USABLE - cur_len >= 3 {
                self.banks[bank_idx].extend_from_slice(&[0x4C, 0xF8, 0x17]);
            }
            self.banks[bank_idx].resize(CODE_BANK_USABLE, 0xEA);
            let next_rom_bank = self
                .first_rom_bank
                .checked_add((bank_idx + 1) as u8)
                .context("compiled Wasm exceeds 255 3E ROM banks (510 KB)")?;
            let sw = self.fx.switch_bank_1000.to_le_bytes();
            self.banks[bank_idx].extend_from_slice(&[
                0xA9,
                next_rom_bank,
                0x4C,
                sw[0],
                sw[1],
                0xEA,
                0xEA,
                0xEA,
            ]);
            assert_eq!(self.banks[bank_idx].len(), 2048);
            self.banks.push(Vec::with_capacity(2048));
        }
        Ok(())
    }

    fn emit_seq(&mut self, bytes: &[u8]) -> Result<()> {
        self.ensure_room(bytes.len())?;
        let bank_idx = self.banks.len() - 1;
        self.banks[bank_idx].extend_from_slice(bytes);
        Ok(())
    }

    fn emit_jsr(&mut self, target: u16) -> Result<()> {
        let le = target.to_le_bytes();
        self.emit_seq(&[0x20, le[0], le[1]])
    }

    fn emit_jmp(&mut self, target: u16) -> Result<()> {
        let le = target.to_le_bytes();
        self.emit_seq(&[0x4C, le[0], le[1]])
    }

    fn emit_lda_jsr(&mut self, imm: u8, target: u16) -> Result<()> {
        let le = target.to_le_bytes();
        self.emit_seq(&[0xA9, imm, 0x20, le[0], le[1]])
    }

    fn emit_lda_ldx_jsr(&mut self, a: u8, x: u8, target: u16) -> Result<()> {
        let le = target.to_le_bytes();
        self.emit_seq(&[0xA9, a, 0xA2, x, 0x20, le[0], le[1]])
    }

    /// Emits a fixed 6-byte intra-function jump to `label_id` (patched to 3-cycle `JMP abs` when
    /// same-bank, or `JSR branch_far_inline; .byte bank, lo, hi` when crossing 2 KB banks).
    fn emit_jump_label(&mut self, label_id: usize) -> Result<()> {
        self.ensure_room(6)?;
        let bank_idx = self.banks.len() - 1;
        let offset_in_bank = self.banks[bank_idx].len();
        self.fixups.push(FarJumpFixup {
            bank_idx,
            offset_in_bank,
            label_id,
        });
        self.banks[bank_idx].extend_from_slice(&[0xEA; 6]);
        Ok(())
    }

    /// Pops `i32` condition into `R0` and branches to `label_id` if condition == 0 (`if_zero == true`)
    /// or condition != 0 (`if_zero == false`), optionally unwinding `drop_under` slots on the taken path.
    fn emit_cond_jump(
        &mut self,
        label_id: usize,
        if_zero: bool,
        drop_under: usize,
        arity: usize,
    ) -> Result<()> {
        // Sequence:
        //   JSR pop_r0_32      (3)
        //   LDA ZP_R0          (2)
        //   ORA ZP_R0+1        (2)
        //   ORA ZP_R0+2        (2)
        //   ORA ZP_R0+3        (2)
        //   BNE/BEQ skip       (2) -> skips unwind + 6-byte jump!
        //   [optional unwind]
        //   [6-byte jump]
        // skip:
        let unwind_bytes = unwind_code(drop_under, arity, &self.fx)?;
        let total = 13 + unwind_bytes.len() + 6;
        self.ensure_room(total)?;
        let pop = self.fx.pop_r0_32.to_le_bytes();
        let skip_op = if if_zero { 0xD0_u8 } else { 0xF0_u8 }; // BNE skips if_zero; BEQ skips if_nonzero
        let skip_rel = (unwind_bytes.len() + 6) as u8;

        let bank_idx = self.banks.len() - 1;
        self.banks[bank_idx].extend_from_slice(&[
            0x20,
            pop[0],
            pop[1],
            0xA5,
            ZP_R0,
            0x05,
            ZP_R0 + 1,
            0x05,
            ZP_R0 + 2,
            0x05,
            ZP_R0 + 3,
            skip_op,
            skip_rel,
        ]);
        self.banks[bank_idx].extend_from_slice(&unwind_bytes);
        let offset_in_bank = self.banks[bank_idx].len();
        self.fixups.push(FarJumpFixup {
            bank_idx,
            offset_in_bank,
            label_id,
        });
        self.banks[bank_idx].extend_from_slice(&[0xEA; 6]);
        Ok(())
    }

    fn maybe_yield(&mut self) -> Result<()> {
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<Vec<u8>>> {
        // Pad final code bank to 2048 bytes
        if let Some(last) = self.banks.last_mut() {
            last.resize(2048, 0xEA);
        }
        let bf = self.fx.branch_far_inline.to_le_bytes();
        for fix in &self.fixups {
            let &(dst_bank, dst_pc) = self
                .labels
                .get(&fix.label_id)
                .ok_or_else(|| anyhow::anyhow!("unresolved Wasm branch label {}", fix.label_id))?;
            let src_bank = self.first_rom_bank + (fix.bank_idx as u8);
            let pc_le = dst_pc.to_le_bytes();
            let slot = &mut self.banks[fix.bank_idx][fix.offset_in_bank..fix.offset_in_bank + 6];
            if src_bank == dst_bank {
                slot.copy_from_slice(&[0x4C, pc_le[0], pc_le[1], 0xEA, 0xEA, 0xEA]);
            } else {
                slot.copy_from_slice(&[0x20, bf[0], bf[1], dst_bank, pc_le[0], pc_le[1]]);
            }
        }
        Ok(self.banks)
    }
}

fn unwind_code(drop_under: usize, arity: usize, fx: &FixedExports) -> Result<Vec<u8>> {
    if drop_under == 0 {
        return Ok(Vec::new());
    }
    ensure!(
        arity <= 1,
        "multi-value Wasm block arity {arity} > 1 is not supported on 6507"
    );
    let helper = if arity == 0 {
        fx.unwind_keep0
    } else {
        fx.unwind_keep1
    };
    let le = helper.to_le_bytes();
    let mut out = Vec::new();
    let mut rem = drop_under;
    while rem > 0 {
        let step = rem.min(255) as u8;
        out.extend_from_slice(&[0xA9, step, 0x20, le[0], le[1]]);
        rem -= usize::from(step);
    }
    Ok(out)
}

/// Compiles a `#![no_std]` integer WebAssembly binary into a bootable Atari 2600 `3E` `.a26` ROM.
pub fn compile_wasm_to_a26(wasm: &[u8]) -> Result<Vec<u8>> {
    let module = parse_module(wasm)?;
    let reachable = compute_reachable(&module)?;

    let num_funcs = module.func_types.len();
    ensure!(
        num_funcs <= 4096,
        "Wasm module has {num_funcs} functions (limit 4096)"
    );
    ensure!(
        module.globals.len() <= 64,
        "Wasm module has {} globals (limit 64)",
        module.globals.len()
    );
    ensure!(
        module.table_len <= 256,
        "Wasm indirect function table has {} entries (limit 256)",
        module.table_len
    );

    let desc_banks = num_funcs.max(1).div_ceil(256);
    let data_start_bank = (ROM_BANK_META as usize) + 1 + desc_banks;
    let data_stream = pack_data_segments(&module.data_segments)?;
    let data_banks_vec = chunk_2k(&data_stream);
    let code_start_bank = data_start_bank + data_banks_vec.len();
    ensure!(
        code_start_bank < 240,
        "metadata + data segments consume {code_start_bank} ROM banks"
    );

    let entries = EntryFuncs {
        start_func: module.start_func.map(|i| i as u16),
        boot_func: module.exports.get("a26_boot").map(|&i| i as u16),
        step_func: module.exports.get("a26_step").map(|&i| i as u16),
        tia_ptr_func: module.exports.get("a26_tia_ptr").map(|&i| i as u16),
        initial_mem_pages: module.initial_pages.max(1),
        table_len: module.table_len as u16,
        data_start_bank: data_start_bank as u8,
        data_start_off: 0,
    };

    // 1. Build Fixed Master Bank ($1800..$1FFF), Math Banks 0 & 1, and VM Bank 2 ($1000..$17FF)
    let (fixed_bank, fx) = build_fixed_bank(entries)?;
    let math32_bank = build_math32_bank(&fx)?;
    let math64_bank = build_math64_bank(&fx)?;
    let vm_bank = build_vm_bank(&fx)?;

    // 2. AOT-compile every reachable Wasm function into native 6507 code banks!
    let mut emitter = CodeEmitter::new(code_start_bank as u8, fx.clone());
    let trap_loc = (code_start_bank as u8, 0x1000_u16);
    let mut descriptors = vec![[0_u8; 8]; num_funcs.max(1)];

    for (func_idx, desc_slot) in descriptors.iter_mut().enumerate().take(num_funcs) {
        let ty_idx = module.func_types[func_idx] as usize;
        let ty = &module.types[ty_idx];
        if !reachable.contains(&(func_idx as u32)) {
            *desc_slot = [trap_loc.0, 0x00, 0x10, 0, 0, 0, 0, 0];
            continue;
        }
        validate_func_type(func_idx, ty)?;
        let (loc, extra_locals) = compile_function(
            func_idx,
            ty,
            &module.types,
            &module.func_types,
            &module.bodies[func_idx],
            &mut emitter,
        )?;
        let pc_le = loc.1.to_le_bytes();
        let loc_le = (extra_locals as u16).to_le_bytes();
        *desc_slot = [
            loc.0,
            pc_le[0],
            pc_le[1],
            ty.params().len() as u8,
            loc_le[0],
            loc_le[1],
            ty.results().len() as u8,
            0,
        ];
    }
    let code_banks = emitter.finish()?;

    // 3. Build ROM_BANK_META (Bank 3) and Function Descriptor Banks (`4 .. 4 + desc_banks`)
    // Globals 0..63 are stored in 8 parallel 128-byte stripes across $1000..$13FF matching `slot_select_x`.
    let mut meta_bank = vec![0_u8; 2048];
    for (g_idx, &val) in module.globals.iter().enumerate() {
        for (stripe, &byte) in val.to_le_bytes().iter().enumerate() {
            meta_bank[stripe * 128 + g_idx] = byte;
        }
    }
    // Fill indirect call table at $1400..$17FF with 0xFF (unassigned slots trap on type mismatch)
    meta_bank[0x0400..0x0800].fill(0xFF);
    for (slot_idx, entry) in module.table_slots.iter().enumerate() {
        if let Some(f_idx) = *entry {
            let f_ty = module.func_types[f_idx as usize] as u16;
            let at = 0x0400 + slot_idx * 4;
            meta_bank[at..at + 2].copy_from_slice(&f_ty.to_le_bytes());
            meta_bank[at + 2..at + 4].copy_from_slice(&(f_idx as u16).to_le_bytes());
        }
    }

    let mut desc_banks_vec = vec![vec![0_u8; 2048]; desc_banks];
    for (f_idx, desc) in descriptors.iter().enumerate() {
        let b = f_idx / 256;
        let off = (f_idx % 256) * 8;
        desc_banks_vec[b][off..off + 8].copy_from_slice(desc);
    }

    // 4. Assemble complete power-of-2 3E `.a26` ROM image with `fixed_bank` at the very last 2 KB!
    let used_banks = 4 + desc_banks_vec.len() + data_banks_vec.len() + code_banks.len() + 1;
    let total_banks = used_banks.next_power_of_two().max(8);
    ensure!(
        total_banks <= 256,
        "compiled Atari 2600 ROM requires {total_banks} 2 KB banks (3E limit is 256 banks / 512 KB)"
    );

    let mut rom = Vec::with_capacity(total_banks * 2048);
    rom.extend_from_slice(&math32_bank);
    rom.extend_from_slice(&math64_bank);
    rom.extend_from_slice(&vm_bank);
    rom.extend_from_slice(&meta_bank);
    for b in &desc_banks_vec {
        rom.extend_from_slice(b);
    }
    for b in &data_banks_vec {
        rom.extend_from_slice(b);
    }
    for b in &code_banks {
        rom.extend_from_slice(b);
    }
    while rom.len() < (total_banks - 1) * 2048 {
        rom.resize(rom.len() + 2048, 0xFF);
    }
    rom.extend_from_slice(&fixed_bank);
    assert_eq!(rom.len(), total_banks * 2048);
    Ok(rom)
}

fn parse_module<'a>(wasm: &'a [u8]) -> Result<ParsedModule<'a>> {
    let mut types = Vec::new();
    let mut func_types = Vec::new();
    let mut bodies = Vec::new();
    let mut globals = Vec::new();
    let mut table_len = 0_usize;
    let mut table_slots: Vec<Option<u32>> = Vec::new();
    let mut data_segments = Vec::new();
    let mut exports = BTreeMap::new();
    let mut start_func = None;
    let mut initial_pages = 1_u8;

    for payload in Parser::new(0).parse_all(wasm) {
        let payload = payload.context("invalid WebAssembly binary")?;
        match payload {
            Payload::ImportSection(reader) => {
                if let Some(imp) = reader.into_iter().next() {
                    let imp = imp?;
                    bail!(
                        "Atari 2600 cartridges cannot link host Wasm import `{}.{}`",
                        imp.module,
                        imp.name
                    );
                }
            }
            Payload::TypeSection(reader) => {
                for rec_group in reader.into_iter_err_on_gc_types() {
                    types.push(rec_group?);
                }
            }
            Payload::FunctionSection(reader) => {
                for ty in reader {
                    func_types.push(ty?);
                }
            }
            Payload::TableSection(reader) => {
                for tbl in reader {
                    let tbl = tbl?;
                    table_len = tbl.ty.initial as usize;
                    table_slots.resize(table_len, None);
                }
            }
            Payload::MemorySection(reader) => {
                for mem in reader {
                    let mem = mem?;
                    ensure!(
                        mem.initial <= 8,
                        "Wasm module asks for {} linear memory pages (512 KiB = 8 pages max on 3E cartridge)",
                        mem.initial
                    );
                    initial_pages = (mem.initial as u8).max(1);
                }
            }
            Payload::GlobalSection(reader) => {
                for glob in reader {
                    let glob = glob?;
                    let val = eval_const_expr(&glob.init_expr, &globals)?;
                    globals.push(val);
                }
            }
            Payload::ExportSection(reader) => {
                for exp in reader {
                    let exp = exp?;
                    if exp.kind == ExternalKind::Func {
                        exports.insert(exp.name.to_string(), exp.index);
                    }
                }
            }
            Payload::StartSection { func, .. } => {
                start_func = Some(func);
            }
            Payload::ElementSection(reader) => {
                for elem in reader {
                    let elem = elem?;
                    if let ElementKind::Active { offset_expr, .. } = elem.kind {
                        let base = eval_const_expr(&offset_expr, &globals)? as usize;
                        match elem.items {
                            ElementItems::Functions(funcs) => {
                                for (i, f) in funcs.into_iter().enumerate() {
                                    let idx = f?;
                                    let slot = base + i;
                                    if slot >= table_slots.len() {
                                        table_slots.resize(slot + 1, None);
                                        table_len = table_slots.len();
                                    }
                                    table_slots[slot] = Some(idx);
                                }
                            }
                            ElementItems::Expressions(_, exprs) => {
                                for (i, expr) in exprs.into_iter().enumerate() {
                                    let expr = expr?;
                                    let mut rdr = expr.get_operators_reader();
                                    if let Ok(Operator::RefFunc { function_index }) = rdr.read() {
                                        let slot = base + i;
                                        if slot >= table_slots.len() {
                                            table_slots.resize(slot + 1, None);
                                            table_len = table_slots.len();
                                        }
                                        table_slots[slot] = Some(function_index);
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
                        let off = eval_const_expr(&offset_expr, &globals)? as u32;
                        data_segments.push((off, seg.data));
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
        "Wasm FunctionSection ({}) and CodeSection ({}) counts mismatch",
        func_types.len(),
        bodies.len()
    );

    Ok(ParsedModule {
        types,
        func_types,
        bodies,
        globals,
        table_len,
        table_slots,
        data_segments,
        exports,
        start_func,
        initial_pages,
    })
}

fn eval_const_expr(expr: &ConstExpr<'_>, globals: &[u64]) -> Result<u64> {
    let mut rdr = expr.get_operators_reader();
    let val = match rdr.read()? {
        Operator::I32Const { value } => (value as u32) as u64,
        Operator::I64Const { value } => value as u64,
        Operator::GlobalGet { global_index } => globals
            .get(global_index as usize)
            .copied()
            .context("const expr references unknown global")?,
        other => bail!("unsupported Wasm const expression operator: {other:?}"),
    };
    Ok(val)
}

fn compute_reachable(module: &ParsedModule<'_>) -> Result<BTreeSet<u32>> {
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::new();

    for root in [
        module.start_func,
        module.exports.get("a26_boot").copied(),
        module.exports.get("a26_step").copied(),
        module.exports.get("a26_tia_ptr").copied(),
    ]
    .into_iter()
    .flatten()
    {
        if seen.insert(root) {
            queue.push_back(root);
        }
    }
    for f in module.table_slots.iter().flatten() {
        if seen.insert(*f) {
            queue.push_back(*f);
        }
    }

    while let Some(f_idx) = queue.pop_front() {
        let body = &module.bodies[f_idx as usize];
        let mut ops = body.get_operators_reader()?;
        while !ops.eof() {
            match ops.read()? {
                Operator::Call { function_index } | Operator::RefFunc { function_index }
                    if seen.insert(function_index) =>
                {
                    queue.push_back(function_index);
                }
                _ => {}
            }
        }
    }
    Ok(seen)
}

fn validate_func_type(func_idx: usize, ty: &FuncType) -> Result<()> {
    ensure!(
        ty.params().len() <= 255,
        "function {func_idx} has > 255 parameters"
    );
    ensure!(
        ty.results().len() <= 1,
        "function {func_idx} returns {} values (MVP 0 or 1 supported)",
        ty.results().len()
    );
    for vt in ty.params().iter().chain(ty.results()) {
        ensure!(
            matches!(vt, ValType::I32 | ValType::I64),
            "function {func_idx} uses non-integer Wasm value type {vt:?} (Atari 2600 is integer-only)"
        );
    }
    Ok(())
}

/// Splits zero spans of >= 16 bytes out of active data segments so 3E RAM boot init only copies non-zero data.
fn pack_data_segments(segments: &[(u32, &[u8])]) -> Result<Vec<u8>> {
    let mut stream = Vec::new();
    for &(base_addr, data) in segments {
        if data.is_empty() {
            continue;
        }
        ensure!(
            (base_addr as usize).saturating_add(data.len()) <= 8 * 65536,
            "Wasm data segment at 0x{base_addr:X} ({} bytes) exceeds 512 KiB linear memory",
            data.len()
        );
        let mut pos = 0;
        while pos < data.len() {
            while pos < data.len() && data[pos] == 0 {
                pos += 1;
            }
            if pos >= data.len() {
                break;
            }
            let chunk_start = pos;
            while pos < data.len() {
                let zero_run = data[pos..].iter().take_while(|&&b| b == 0).count();
                if zero_run >= 16 {
                    break;
                }
                pos += zero_run.max(1);
                // Keep chunks <= 4096 bytes
                if pos - chunk_start >= 4096 {
                    break;
                }
            }
            let slice = &data[chunk_start..pos];
            let addr = (base_addr as usize + chunk_start) as u32;
            let addr_le = addr.to_le_bytes();
            let len = slice.len() as u16;
            stream.extend_from_slice(&addr_le[0..3]);
            stream.extend_from_slice(&len.to_le_bytes());
            stream.extend_from_slice(slice);
        }
    }
    // End-of-stream terminator (`24-bit addr = 0, u16 len = 0` -> 5 zero bytes)
    stream.extend_from_slice(&[0, 0, 0, 0, 0]);
    Ok(stream)
}

fn chunk_2k(bytes: &[u8]) -> Vec<Vec<u8>> {
    if bytes.is_empty() {
        return vec![vec![0_u8; 2048]];
    }
    bytes
        .chunks(2048)
        .map(|c| {
            let mut b = vec![0_u8; 2048];
            b[..c.len()].copy_from_slice(c);
            b
        })
        .collect()
}

fn block_sig(bt: BlockType, types: &[FuncType]) -> Result<(usize, usize)> {
    Ok(match bt {
        BlockType::Empty => (0, 0),
        BlockType::Type(vt) => {
            ensure!(
                matches!(vt, ValType::I32 | ValType::I64),
                "non-integer Wasm block result {vt:?}"
            );
            (0, 1)
        }
        BlockType::FuncType(idx) => {
            let ty = types
                .get(idx as usize)
                .context("invalid Wasm block type index")?;
            ensure!(
                ty.results().len() <= 1,
                "multi-value Wasm block results > 1 unsupported"
            );
            (ty.params().len(), ty.results().len())
        }
    })
}

fn compile_function(
    func_idx: usize,
    ty: &FuncType,
    all_types: &[FuncType],
    func_types: &[u32],
    body: &wasmparser::FunctionBody<'_>,
    em: &mut CodeEmitter,
) -> Result<((u8, u16), usize)> {
    let mut local_types: Vec<ValType> = ty.params().to_vec();
    let mut extra_locals = 0_usize;
    let mut locals_reader = body.get_locals_reader()?;
    for _ in 0..locals_reader.get_count() {
        let (cnt, vt) = locals_reader.read()?;
        ensure!(
            matches!(vt, ValType::I32 | ValType::I64),
            "function {func_idx} declares non-integer local {vt:?}"
        );
        extra_locals = extra_locals
            .checked_add(cnt as usize)
            .context("local count overflow")?;
        if ty.params().len() + extra_locals <= 512 {
            local_types.extend(std::iter::repeat_n(vt, cnt as usize));
        }
    }
    ensure!(
        ty.params().len() + extra_locals <= 512,
        "function {func_idx} uses > 512 local slots"
    );

    let entry_loc = em.cur_location(8)?;
    em.ops_since_yield = 0;

    let func_end_label = em.alloc_label();
    let res_arity = ty.results().len();
    let mut ctrl = vec![CtrlFrame {
        kind: CtrlKind::Function,
        entry_depth: 0,
        end_depth: res_arity,
        br_arity: res_arity,
        br_label: func_end_label,
        end_label: func_end_label,
        else_label: func_end_label,
        entry_ops: 0,
        unreachable: false,
    }];
    let mut depth = 0_usize;

    let fx = em.fx.clone();
    let mut ops = body.get_operators_reader()?;
    while !ops.eof() {
        let op = ops.read()?;
        let is_unreach = ctrl.last().is_some_and(|f| f.unreachable);

        match op {
            Operator::Block { blockty } => {
                let (params, results) = block_sig(blockty, all_types)?;
                let base = if is_unreach {
                    ctrl.last().map_or(0, |f| f.entry_depth)
                } else {
                    depth - params
                };
                let end_lbl = em.alloc_label();
                ctrl.push(CtrlFrame {
                    kind: CtrlKind::Block,
                    entry_depth: base,
                    end_depth: base + results,
                    br_arity: results,
                    br_label: end_lbl,
                    end_label: end_lbl,
                    else_label: end_lbl,
                    entry_ops: em.ops_since_yield,
                    unreachable: is_unreach,
                });
            }
            Operator::Loop { blockty } => {
                let (params, results) = block_sig(blockty, all_types)?;
                let base = if is_unreach {
                    ctrl.last().map_or(0, |f| f.entry_depth)
                } else {
                    depth - params
                };
                let loop_lbl = em.alloc_label();
                let end_lbl = em.alloc_label();
                if !is_unreach {
                    em.bind_label(loop_lbl)?;
                    em.emit_jsr(fx.tv_yield_check)?;
                    em.ops_since_yield = 0;
                }
                ctrl.push(CtrlFrame {
                    kind: CtrlKind::Loop,
                    entry_depth: base,
                    end_depth: base + results,
                    br_arity: params,
                    br_label: loop_lbl,
                    end_label: end_lbl,
                    else_label: end_lbl,
                    entry_ops: 0,
                    unreachable: is_unreach,
                });
            }
            Operator::If { blockty } => {
                let (params, results) = block_sig(blockty, all_types)?;
                let else_lbl = em.alloc_label();
                let end_lbl = em.alloc_label();
                let base = if is_unreach {
                    ctrl.last().map_or(0, |f| f.entry_depth)
                } else {
                    depth -= 1; // pop i32 condition
                    em.emit_cond_jump(else_lbl, true, 0, 0)?;
                    em.maybe_yield()?;
                    depth - params
                };
                ctrl.push(CtrlFrame {
                    kind: CtrlKind::If { has_else: false },
                    entry_depth: base,
                    end_depth: base + results,
                    br_arity: results,
                    br_label: end_lbl,
                    end_label: end_lbl,
                    else_label: else_lbl,
                    entry_ops: em.ops_since_yield,
                    unreachable: is_unreach,
                });
            }
            Operator::Else => {
                let parent_unreach = ctrl.len() >= 2 && ctrl[ctrl.len() - 2].unreachable;
                let top = ctrl.last_mut().context("Wasm Else without If")?;
                let then_ops = if top.unreachable {
                    0
                } else {
                    em.ops_since_yield
                };
                if !top.unreachable {
                    em.emit_jump_label(top.end_label)?;
                }
                top.kind = CtrlKind::If { has_else: true };
                if !parent_unreach {
                    em.bind_label(top.else_label)?;
                }
                em.ops_since_yield = top.entry_ops;
                top.entry_ops = then_ops;
                top.unreachable = parent_unreach;
                depth = top.entry_depth;
            }
            Operator::End => {
                let frame = ctrl.pop().context("Wasm End on empty control stack")?;
                let parent_unreach = ctrl.last().is_some_and(|f| f.unreachable);
                if matches!(frame.kind, CtrlKind::If { has_else: false }) && !parent_unreach {
                    em.bind_label(frame.else_label)?;
                }
                if !parent_unreach {
                    em.bind_label(frame.end_label)?;
                    em.ops_since_yield = em.ops_since_yield.max(frame.entry_ops);
                    if em.ops_since_yield >= 4 {
                        em.ops_since_yield = 0;
                        em.emit_jsr(fx.tv_yield_check)?;
                    }
                }
                depth = frame.end_depth;
                if ctrl.is_empty() {
                    em.emit_jmp(fx.wasm_ret)?;
                }
            }
            _ if is_unreach => {
                // Polymorphic dead code after unconditional transfer: skip until Else or End.
                continue;
            }

            Operator::Nop | Operator::DataDrop { .. } | Operator::ElemDrop { .. } => {}
            Operator::Unreachable => {
                em.emit_jmp(fx.trap_unreachable)?;
                ctrl.last_mut().unwrap().unreachable = true;
            }
            Operator::Return => {
                em.emit_jmp(fx.wasm_ret)?;
                ctrl.last_mut().unwrap().unreachable = true;
            }
            Operator::Br { relative_depth } => {
                let target = branch_target(
                    &mut ctrl,
                    relative_depth,
                    em.ops_since_yield.saturating_add(2),
                )?;
                let drop_under = depth.saturating_sub(target.entry_depth + target.br_arity);
                let uw = unwind_code(drop_under, target.br_arity, &fx)?;
                if !uw.is_empty() {
                    em.emit_seq(&uw)?;
                }
                em.emit_jump_label(target.br_label)?;
                ctrl.last_mut().unwrap().unreachable = true;
            }
            Operator::BrIf { relative_depth } => {
                depth -= 1; // pop condition
                em.maybe_yield()?;
                let target = branch_target(
                    &mut ctrl,
                    relative_depth,
                    em.ops_since_yield.saturating_add(2),
                )?;
                let drop_under = depth.saturating_sub(target.entry_depth + target.br_arity);
                em.emit_cond_jump(target.br_label, false, drop_under, target.br_arity)?;
            }
            Operator::BrTable { targets } => {
                depth -= 1; // pop selector index
                em.emit_jsr(fx.pop_r0_32)?;
                em.emit_jsr(fx.tv_yield_check)?;
                for (case_idx, rel) in targets.targets().enumerate() {
                    if case_idx > 0 && case_idx % 8 == 0 {
                        em.emit_jsr(fx.tv_yield_check)?;
                    }
                    let rel = rel?;
                    let target = branch_target(&mut ctrl, rel, 3)?;
                    let drop_under = depth.saturating_sub(target.entry_depth + target.br_arity);
                    let uw = unwind_code(drop_under, target.br_arity, &fx)?;
                    let c = (case_idx as u32).to_le_bytes();
                    let next_case_lbl = em.alloc_label();
                    // Compare R0[0..3] == case_idx; if unequal jump to next_case_lbl
                    for (bi, &cb) in c.iter().enumerate() {
                        em.ensure_room(12)?;
                        em.emit_seq(&[0xA5, ZP_R0 + (bi as u8), 0xC9, cb, 0xF0, 0x06])?;
                        em.emit_jump_label(next_case_lbl)?;
                    }
                    if !uw.is_empty() {
                        em.emit_seq(&uw)?;
                    }
                    em.emit_jump_label(target.br_label)?;
                    em.bind_label(next_case_lbl)?;
                }
                let def_target = branch_target(&mut ctrl, targets.default(), 3)?;
                let drop_under = depth.saturating_sub(def_target.entry_depth + def_target.br_arity);
                let uw = unwind_code(drop_under, def_target.br_arity, &fx)?;
                if !uw.is_empty() {
                    em.emit_seq(&uw)?;
                }
                em.emit_jump_label(def_target.br_label)?;
                ctrl.last_mut().unwrap().unreachable = true;
            }

            Operator::Call { function_index } => {
                let callee_ty_idx = *func_types
                    .get(function_index as usize)
                    .context("Wasm call function_index out of bounds")?;
                let callee_ty = &all_types[callee_ty_idx as usize];
                depth = depth - callee_ty.params().len() + callee_ty.results().len();
                em.emit_lda_ldx_jsr(
                    (function_index & 0xFF) as u8,
                    ((function_index >> 8) & 0xFF) as u8,
                    fx.wasm_call_direct,
                )?;
                em.ops_since_yield = 0;
            }
            Operator::CallIndirect { type_index, .. } => {
                let callee_ty = all_types
                    .get(type_index as usize)
                    .context("Wasm call_indirect type_index out of bounds")?;
                depth = depth - 1 - callee_ty.params().len() + callee_ty.results().len();
                em.emit_lda_ldx_jsr(
                    (type_index & 0xFF) as u8,
                    ((type_index >> 8) & 0xFF) as u8,
                    fx.wasm_call_indirect,
                )?;
                em.ops_since_yield = 0;
            }

            Operator::Drop => {
                depth -= 1;
                em.emit_jsr(fx.op_drop)?;
                em.maybe_yield()?;
            }
            Operator::Select | Operator::TypedSelect { .. } => {
                depth -= 2;
                em.emit_lda_jsr(VM_SELECT, fx.call_vm_op)?;
                em.ops_since_yield = 0;
            }

            Operator::LocalGet { local_index } => {
                depth += 1;
                if local_index <= 255 {
                    let helper = if local_types.get(local_index as usize) == Some(&ValType::I32) {
                        fx.local_get32_u8
                    } else {
                        fx.local_get_u8
                    };
                    em.emit_lda_jsr(local_index as u8, helper)?;
                } else {
                    emit_u16_idx_vm(em, &fx, local_index as u16, VM_LOCAL_GET)?;
                }
                em.maybe_yield()?;
            }
            Operator::LocalSet { local_index } => {
                depth -= 1;
                if local_index <= 255 {
                    let helper = if local_types.get(local_index as usize) == Some(&ValType::I32) {
                        fx.local_set32_u8
                    } else {
                        fx.local_set_u8
                    };
                    em.emit_lda_jsr(local_index as u8, helper)?;
                } else {
                    emit_u16_idx_vm(em, &fx, local_index as u16, VM_LOCAL_SET)?;
                }
                em.maybe_yield()?;
            }
            Operator::LocalTee { local_index } => {
                if local_index <= 255 {
                    em.emit_lda_jsr(local_index as u8, fx.local_tee_u8)?;
                } else {
                    emit_u16_idx_vm(em, &fx, local_index as u16, VM_LOCAL_TEE)?;
                }
                em.ops_since_yield = 0;
            }

            Operator::GlobalGet { global_index } => {
                depth += 1;
                emit_u16_idx_vm(em, &fx, global_index as u16, VM_GLOBAL_GET)?;
                em.ops_since_yield = 0;
            }
            Operator::GlobalSet { global_index } => {
                depth -= 1;
                emit_u16_idx_vm(em, &fx, global_index as u16, VM_GLOBAL_SET)?;
                em.ops_since_yield = 0;
            }

            Operator::I32Const { value } => {
                depth += 1;
                let u = value as u32;
                if u == 0 {
                    em.emit_jsr(fx.push_zero)?;
                } else if u <= 255 {
                    em.emit_lda_jsr(u as u8, fx.push_u8)?;
                } else {
                    let b = u.to_le_bytes();
                    let pr = fx.push_r0_32.to_le_bytes();
                    em.emit_seq(&[
                        0xA9,
                        b[0],
                        0x85,
                        ZP_R0,
                        0xA9,
                        b[1],
                        0x85,
                        ZP_R0 + 1,
                        0xA9,
                        b[2],
                        0x85,
                        ZP_R0 + 2,
                        0xA9,
                        b[3],
                        0x85,
                        ZP_R0 + 3,
                        0x20,
                        pr[0],
                        pr[1],
                    ])?;
                }
                em.maybe_yield()?;
            }
            Operator::I64Const { value } => {
                depth += 1;
                let u = value as u64;
                if u == 0 {
                    em.emit_jsr(fx.push_zero)?;
                } else if u <= 255 {
                    em.emit_lda_jsr(u as u8, fx.push_u8)?;
                } else {
                    let b = u.to_le_bytes();
                    let mut seq = Vec::with_capacity(35);
                    for (i, &byte) in b.iter().enumerate() {
                        seq.extend_from_slice(&[0xA9, byte, 0x85, ZP_R0 + (i as u8)]);
                    }
                    let pr = fx.push_r0_64.to_le_bytes();
                    seq.extend_from_slice(&[0x20, pr[0], pr[1]]);
                    em.emit_seq(&seq)?;
                }
                em.maybe_yield()?;
            }

            // Memory Loads
            Operator::I32Load { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD32_U)?,
            Operator::I32Load8U { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD8_U)?,
            Operator::I32Load8S { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD8_S)?,
            Operator::I32Load16U { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD16_U)?,
            Operator::I32Load16S { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD16_S)?,
            Operator::I64Load { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD64)?,
            Operator::I64Load8U { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD8_U)?,
            Operator::I64Load8S { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD8_S)?,
            Operator::I64Load16U { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD16_U)?,
            Operator::I64Load16S { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD16_S)?,
            Operator::I64Load32U { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD32_U)?,
            Operator::I64Load32S { memarg } => emit_load(em, &fx, memarg.offset, MEM_LOAD32_S)?,

            // Memory Stores
            Operator::I32Store { memarg } | Operator::I64Store32 { memarg } => {
                depth -= 2;
                emit_store(em, &fx, memarg.offset, MEM_STORE32)?;
            }
            Operator::I32Store8 { memarg } | Operator::I64Store8 { memarg } => {
                depth -= 2;
                emit_store(em, &fx, memarg.offset, MEM_STORE8)?;
            }
            Operator::I32Store16 { memarg } | Operator::I64Store16 { memarg } => {
                depth -= 2;
                emit_store(em, &fx, memarg.offset, MEM_STORE16)?;
            }
            Operator::I64Store { memarg } => {
                depth -= 2;
                emit_store(em, &fx, memarg.offset, MEM_STORE64)?;
            }

            Operator::MemorySize { .. } => {
                depth += 1;
                em.emit_lda_jsr(B1_MEM_SIZE, fx.call_bank1_op)?;
                em.ops_since_yield = 0;
            }
            Operator::MemoryGrow { .. } => {
                em.emit_lda_jsr(B1_MEM_GROW, fx.call_bank1_op)?;
                em.ops_since_yield = 0;
            }
            Operator::MemoryCopy { .. } => {
                depth -= 3;
                em.emit_lda_jsr(B1_MEM_COPY, fx.call_bank1_op)?;
                em.ops_since_yield = 0;
            }
            Operator::MemoryFill { .. } => {
                depth -= 3;
                em.emit_lda_jsr(B1_MEM_FILL, fx.call_bank1_op)?;
                em.ops_since_yield = 0;
            }

            // i32 Unary
            Operator::I32Eqz => {
                em.emit_lda_jsr(VM_I32_EQZ, fx.call_vm_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Clz => {
                em.emit_lda_jsr(B0_CLZ, fx.call_bank0_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Ctz => {
                em.emit_lda_jsr(B0_CTZ, fx.call_bank0_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Popcnt => {
                em.emit_lda_jsr(B0_POPCNT, fx.call_bank0_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Extend8S => {
                em.emit_lda_jsr(B0_EXTEND8_S, fx.call_bank0_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Extend16S => {
                em.emit_lda_jsr(B0_EXTEND16_S, fx.call_bank0_op)?;
                em.ops_since_yield = 0;
            }

            // i32 Binary
            Operator::I32Add => {
                depth -= 1;
                em.emit_lda_jsr(VM_I32_ADD, fx.call_vm_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Sub => {
                depth -= 1;
                em.emit_lda_jsr(VM_I32_SUB, fx.call_vm_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32And => {
                depth -= 1;
                em.emit_lda_jsr(VM_I32_AND, fx.call_vm_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Or => {
                depth -= 1;
                em.emit_lda_jsr(VM_I32_OR, fx.call_vm_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Xor => {
                depth -= 1;
                em.emit_lda_jsr(VM_I32_XOR, fx.call_vm_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Eq => {
                depth -= 1;
                em.emit_lda_jsr(VM_I32_EQ, fx.call_vm_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Ne => {
                depth -= 1;
                em.emit_lda_jsr(VM_I32_NE, fx.call_vm_op)?;
                em.ops_since_yield = 0;
            }
            Operator::I32Mul => emit_b0_bin(em, &fx, &mut depth, B0_MUL)?,
            Operator::I32DivU => emit_b0_bin(em, &fx, &mut depth, B0_DIV_U)?,
            Operator::I32DivS => emit_b0_bin(em, &fx, &mut depth, B0_DIV_S)?,
            Operator::I32RemU => emit_b0_bin(em, &fx, &mut depth, B0_REM_U)?,
            Operator::I32RemS => emit_b0_bin(em, &fx, &mut depth, B0_REM_S)?,
            Operator::I32Shl => emit_b0_bin(em, &fx, &mut depth, B0_SHL)?,
            Operator::I32ShrU => emit_b0_bin(em, &fx, &mut depth, B0_SHR_U)?,
            Operator::I32ShrS => emit_b0_bin(em, &fx, &mut depth, B0_SHR_S)?,
            Operator::I32Rotl => emit_b0_bin(em, &fx, &mut depth, B0_ROTL)?,
            Operator::I32Rotr => emit_b0_bin(em, &fx, &mut depth, B0_ROTR)?,
            Operator::I32LtU => emit_b0_bin(em, &fx, &mut depth, B0_LT_U)?,
            Operator::I32LtS => emit_b0_bin(em, &fx, &mut depth, B0_LT_S)?,
            Operator::I32GtU => emit_b0_bin(em, &fx, &mut depth, B0_GT_U)?,
            Operator::I32GtS => emit_b0_bin(em, &fx, &mut depth, B0_GT_S)?,
            Operator::I32LeU => emit_b0_bin(em, &fx, &mut depth, B0_LE_U)?,
            Operator::I32LeS => emit_b0_bin(em, &fx, &mut depth, B0_LE_S)?,
            Operator::I32GeU => emit_b0_bin(em, &fx, &mut depth, B0_GE_U)?,
            Operator::I32GeS => emit_b0_bin(em, &fx, &mut depth, B0_GE_S)?,

            // i64 Unary & Conversions
            Operator::I64Eqz => emit_b1_un(em, &fx, B1_EQZ64)?,
            Operator::I64Clz => emit_b1_un(em, &fx, B1_CLZ64)?,
            Operator::I64Ctz => emit_b1_un(em, &fx, B1_CTZ64)?,
            Operator::I64Popcnt => emit_b1_un(em, &fx, B1_POPCNT64)?,
            Operator::I64Extend8S => emit_b1_un(em, &fx, B1_EXTEND8_S64)?,
            Operator::I64Extend16S => emit_b1_un(em, &fx, B1_EXTEND16_S64)?,
            Operator::I64Extend32S => emit_b1_un(em, &fx, B1_EXTEND32_S64)?,
            Operator::I64ExtendI32U => emit_b1_un(em, &fx, B1_EXTEND_I32_U)?,
            Operator::I64ExtendI32S => emit_b1_un(em, &fx, B1_EXTEND_I32_S)?,
            Operator::I32WrapI64 => emit_b1_un(em, &fx, B1_WRAP_I64)?,

            // i64 Binary
            Operator::I64Add => emit_b1_bin(em, &fx, &mut depth, B1_ADD64)?,
            Operator::I64Sub => emit_b1_bin(em, &fx, &mut depth, B1_SUB64)?,
            Operator::I64And => emit_b1_bin(em, &fx, &mut depth, B1_AND64)?,
            Operator::I64Or => emit_b1_bin(em, &fx, &mut depth, B1_OR64)?,
            Operator::I64Xor => emit_b1_bin(em, &fx, &mut depth, B1_XOR64)?,
            Operator::I64Mul => emit_b1_bin(em, &fx, &mut depth, B1_MUL64)?,
            Operator::I64DivU => emit_b1_bin(em, &fx, &mut depth, B1_DIV_U64)?,
            Operator::I64DivS => emit_b1_bin(em, &fx, &mut depth, B1_DIV_S64)?,
            Operator::I64RemU => emit_b1_bin(em, &fx, &mut depth, B1_REM_U64)?,
            Operator::I64RemS => emit_b1_bin(em, &fx, &mut depth, B1_REM_S64)?,
            Operator::I64Shl => emit_b1_bin(em, &fx, &mut depth, B1_SHL64)?,
            Operator::I64ShrU => emit_b1_bin(em, &fx, &mut depth, B1_SHR_U64)?,
            Operator::I64ShrS => emit_b1_bin(em, &fx, &mut depth, B1_SHR_S64)?,
            Operator::I64Rotl => emit_b1_bin(em, &fx, &mut depth, B1_ROTL64)?,
            Operator::I64Rotr => emit_b1_bin(em, &fx, &mut depth, B1_ROTR64)?,
            Operator::I64Eq => emit_b1_bin(em, &fx, &mut depth, B1_EQ64)?,
            Operator::I64Ne => emit_b1_bin(em, &fx, &mut depth, B1_NE64)?,
            Operator::I64LtU => emit_b1_bin(em, &fx, &mut depth, B1_LT_U64)?,
            Operator::I64LtS => emit_b1_bin(em, &fx, &mut depth, B1_LT_S64)?,
            Operator::I64GtU => emit_b1_bin(em, &fx, &mut depth, B1_GT_U64)?,
            Operator::I64GtS => emit_b1_bin(em, &fx, &mut depth, B1_GT_S64)?,
            Operator::I64LeU => emit_b1_bin(em, &fx, &mut depth, B1_LE_U64)?,
            Operator::I64LeS => emit_b1_bin(em, &fx, &mut depth, B1_LE_S64)?,
            Operator::I64GeU => emit_b1_bin(em, &fx, &mut depth, B1_GE_U64)?,
            Operator::I64GeS => emit_b1_bin(em, &fx, &mut depth, B1_GE_S64)?,

            other => bail!(
                "function {func_idx} contains unsupported Wasm operator on Atari 2600 6507: {other:?}"
            ),
        }
    }
    Ok((entry_loc, extra_locals))
}

fn emit_b0_bin(em: &mut CodeEmitter, fx: &FixedExports, depth: &mut usize, code: u8) -> Result<()> {
    *depth -= 1;
    em.emit_lda_jsr(code, fx.call_bank0_op)?;
    em.ops_since_yield = 0;
    Ok(())
}

fn emit_b1_un(em: &mut CodeEmitter, fx: &FixedExports, code: u8) -> Result<()> {
    em.emit_lda_jsr(code, fx.call_bank1_op)?;
    em.ops_since_yield = 0;
    Ok(())
}

fn emit_b1_bin(em: &mut CodeEmitter, fx: &FixedExports, depth: &mut usize, code: u8) -> Result<()> {
    *depth -= 1;
    em.emit_lda_jsr(code, fx.call_bank1_op)?;
    em.ops_since_yield = 0;
    Ok(())
}

fn emit_u16_idx_vm(em: &mut CodeEmitter, fx: &FixedExports, idx: u16, vm_op: u8) -> Result<()> {
    let le = idx.to_le_bytes();
    let cv = fx.call_vm_op.to_le_bytes();
    em.emit_seq(&[
        0xA9,
        le[0],
        0x85,
        ZP_IDX,
        0xA9,
        le[1],
        0x85,
        ZP_IDX + 1,
        0xA9,
        vm_op,
        0x20,
        cv[0],
        cv[1],
    ])
}

fn emit_load(em: &mut CodeEmitter, fx: &FixedExports, offset: u64, kind: u8) -> Result<()> {
    if offset > u64::from(u32::MAX) {
        em.emit_jsr(fx.trap_unreachable)?;
        return Ok(());
    }
    let off = offset as u32;
    let cv = fx.call_vm_op.to_le_bytes();
    if off > 0 {
        let b = off.to_le_bytes();
        em.emit_seq(&[
            0xA9,
            b[0],
            0x85,
            ZP_R0,
            0xA9,
            b[1],
            0x85,
            ZP_R0 + 1,
            0xA9,
            b[2],
            0x85,
            ZP_R0 + 2,
            0xA9,
            b[3],
            0x85,
            ZP_R0 + 3,
            0xA9,
            VM_ADD_TOS_R0,
            0x20,
            cv[0],
            cv[1],
        ])?;
    }
    em.emit_seq(&[
        0xA9,
        kind,
        0x85,
        ZP_TMP1,
        0xA9,
        VM_MEM_LOAD,
        0x20,
        cv[0],
        cv[1],
    ])?;
    em.ops_since_yield = 0;
    Ok(())
}

fn emit_store(em: &mut CodeEmitter, fx: &FixedExports, offset: u64, width: u8) -> Result<()> {
    if offset > u64::from(u32::MAX) {
        em.emit_jsr(fx.trap_unreachable)?;
        return Ok(());
    }
    let off = offset as u32;
    let cv = fx.call_vm_op.to_le_bytes();
    if off == 0 {
        em.emit_seq(&[
            0xA9,
            width,
            0x85,
            ZP_TMP1,
            0xA9,
            VM_MEM_STORE,
            0x20,
            cv[0],
            cv[1],
        ])?;
    } else {
        let b = off.to_le_bytes();
        em.emit_seq(&[
            0xA9,
            b[0],
            0x85,
            ZP_R3,
            0xA9,
            b[1],
            0x85,
            ZP_R3 + 1,
            0xA9,
            b[2],
            0x85,
            ZP_R3 + 2,
            0xA9,
            b[3],
            0x85,
            ZP_R3 + 3,
            0xA9,
            width,
            0x85,
            ZP_TMP1,
            0xA9,
            VM_MEM_STORE_OFF_R3,
            0x20,
            cv[0],
            cv[1],
        ])?;
    }
    em.ops_since_yield = 0;
    Ok(())
}

fn branch_target(ctrl: &mut [CtrlFrame], rel: u32, cur_ops: u8) -> Result<CtrlFrame> {
    let idx = ctrl
        .len()
        .checked_sub(1 + rel as usize)
        .context("Wasm branch relative_depth out of bounds")?;
    ctrl[idx].entry_ops = ctrl[idx].entry_ops.max(cur_ops);
    Ok(ctrl[idx].clone())
}
