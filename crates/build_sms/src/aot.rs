//! WebAssembly-to-Zilog-Z80 native machine code AOT compiler and `.sms` cartridge ROM linker.

use crate::kernel::{
    BOOT_DATA_SEGS, BOOT_GLOBALS_INIT, BOOT_INIT_BASE, BootMode, FUNC_DIR_FIRST_BANK,
    FUNC_TYPES_BASE, GLOBALS_BASE, INDIRECT_TABLE_BASE, KernelBank0, build_bank0,
};
use crate::rom::{BANK_SIZE, HEADER_OFFSET, SmsRegion, padded_rom_len, stamp_tmr_sega_header};
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
use wasmparser::{
    CompositeInnerType, ConstExpr, DataKind, ElementItems, ElementKind, ExternalKind, FunctionBody,
    Operator, Parser, Payload, ValType,
};

const MAX_FUNCTIONS: usize = 4096;
const MAX_INDIRECT_TABLE: usize = 2048;
const MAX_GLOBALS: usize = 56;
const MAX_WASM_PAGES: u16 = 8; // 8 * 64 KiB = 512 KiB = 32 Cart RAM banks

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotWidth {
    W32,
    W64,
}

impl SlotWidth {
    fn of(vt: ValType) -> Result<SlotWidth> {
        match vt {
            ValType::I32 | ValType::F32 | ValType::Ref(_) => Ok(SlotWidth::W32),
            ValType::I64 | ValType::F64 => Ok(SlotWidth::W64),
            ValType::V128 => bail!("Wasm SIMD v128 is not supported on Zilog Z80"),
        }
    }

    fn bytes(self) -> u16 {
        match self {
            SlotWidth::W32 => 4,
            SlotWidth::W64 => 8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FuncSig {
    params: Vec<SlotWidth>,
    results: Vec<SlotWidth>,
}

impl FuncSig {
    fn params_bytes(&self) -> u16 {
        self.params.iter().map(|w| w.bytes()).sum()
    }

    fn results_bytes(&self) -> u16 {
        self.results.iter().map(|w| w.bytes()).sum()
    }
}

#[derive(Clone, Debug)]
struct ActiveDataSeg {
    dst_linear: u32,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
struct ParsedWasm<'a> {
    sigs: Vec<FuncSig>,
    canonical_type_ids: Vec<u16>,
    func_type_indices: Vec<u32>,
    initial_pages: u16,
    max_pages: u16,
    globals: Vec<(SlotWidth, u64)>,
    indirect_table: Vec<u16>,
    exports: BTreeMap<String, u16>,
    start_fn: Option<u16>,
    bodies: Vec<FunctionBody<'a>>,
    data_segs: Vec<ActiveDataSeg>,
}

fn parse_wasm(wasm: &[u8]) -> Result<ParsedWasm<'_>> {
    let mut sigs = Vec::new();
    let mut canonical_type_ids = Vec::new();
    let mut func_type_indices = Vec::new();
    let mut initial_pages = 1u16;
    let mut max_pages = MAX_WASM_PAGES;
    let mut globals = Vec::new();
    let mut indirect_table = vec![0xFFFFu16; MAX_INDIRECT_TABLE];
    let mut exports = BTreeMap::new();
    let mut start_fn = None;
    let mut bodies = Vec::new();
    let mut data_segs = Vec::new();

    for payload in Parser::new(0).parse_all(wasm) {
        let payload = payload.context("parsing WebAssembly module")?;
        match payload {
            Payload::TypeSection(reader) => {
                for rec_group in reader {
                    let rec_group = rec_group?;
                    for sub in rec_group.into_types() {
                        let CompositeInnerType::Func(f) = sub.composite_type.inner else {
                            bail!("non-function composite type is unsupported");
                        };
                        let params = f
                            .params()
                            .iter()
                            .copied()
                            .map(SlotWidth::of)
                            .collect::<Result<Vec<_>>>()?;
                        let results = f
                            .results()
                            .iter()
                            .copied()
                            .map(SlotWidth::of)
                            .collect::<Result<Vec<_>>>()?;
                        let sig = FuncSig { params, results };
                        let canon = sigs
                            .iter()
                            .position(|existing| existing == &sig)
                            .unwrap_or(sigs.len()) as u16;
                        canonical_type_ids.push(canon);
                        sigs.push(sig);
                    }
                }
            }
            Payload::ImportSection(reader) => {
                if let Some(imp) = reader.into_iter().next() {
                    let imp = imp?;
                    bail!(
                        "Wasm module contains unsupported host import `{}.{}` (SMS cartridge builds must be self-contained)",
                        imp.module,
                        imp.name
                    );
                }
            }
            Payload::FunctionSection(reader) => {
                for ty_idx in reader {
                    func_type_indices.push(ty_idx?);
                }
                ensure!(
                    func_type_indices.len() <= MAX_FUNCTIONS,
                    "Wasm module defines {} functions (max {})",
                    func_type_indices.len(),
                    MAX_FUNCTIONS
                );
            }
            Payload::TableSection(reader) => {
                for table in reader {
                    let t = table?;
                    ensure!(
                        t.ty.initial <= MAX_INDIRECT_TABLE as u64,
                        "Wasm indirect table initial size {} exceeds {}",
                        t.ty.initial,
                        MAX_INDIRECT_TABLE
                    );
                }
            }
            Payload::MemorySection(reader) => {
                for mem in reader {
                    let mem = mem?;
                    ensure!(
                        mem.initial <= u64::from(MAX_WASM_PAGES),
                        "Wasm module requires {} initial 64 KiB pages ({} KiB), exceeding 512 KiB Cart RAM",
                        mem.initial,
                        mem.initial * 64
                    );
                    initial_pages = (mem.initial as u16).max(1);
                    max_pages = mem
                        .maximum
                        .map_or(MAX_WASM_PAGES, |m| (m as u16).min(MAX_WASM_PAGES))
                        .max(initial_pages);
                }
            }
            Payload::GlobalSection(reader) => {
                for g in reader {
                    let g = g?;
                    let w = SlotWidth::of(g.ty.content_type)?;
                    let val = eval_const_u64(&g.init_expr, &globals)?;
                    globals.push((w, val));
                }
                ensure!(
                    globals.len() <= MAX_GLOBALS,
                    "Wasm module defines {} globals (max {})",
                    globals.len(),
                    MAX_GLOBALS
                );
            }
            Payload::ExportSection(reader) => {
                for exp in reader {
                    let exp = exp?;
                    if exp.kind == ExternalKind::Func {
                        exports.insert(exp.name.to_string(), exp.index as u16);
                    }
                }
            }
            Payload::StartSection { func, .. } => {
                start_fn = Some(func as u16);
            }
            Payload::ElementSection(reader) => {
                for elem in reader {
                    let elem = elem?;
                    if let ElementKind::Active {
                        table_index,
                        offset_expr,
                    } = elem.kind
                        && table_index.unwrap_or(0) == 0
                    {
                        let base = eval_const_u64(&offset_expr, &globals)? as usize;
                        match elem.items {
                            ElementItems::Functions(funcs) => {
                                for (i, f) in funcs.into_iter().enumerate() {
                                    let f = f? as u16;
                                    let slot = base + i;
                                    ensure!(
                                        slot < MAX_INDIRECT_TABLE,
                                        "indirect table element {slot} exceeds {MAX_INDIRECT_TABLE}"
                                    );
                                    indirect_table[slot] = f;
                                }
                            }
                            ElementItems::Expressions(_, exprs) => {
                                for (i, expr) in exprs.into_iter().enumerate() {
                                    let expr = expr?;
                                    let mut rdr = expr.get_operators_reader();
                                    let mut fn_id = 0xFFFFu16;
                                    while !rdr.eof() {
                                        if let Operator::RefFunc { function_index } = rdr.read()? {
                                            fn_id = function_index as u16;
                                        }
                                    }
                                    let slot = base + i;
                                    ensure!(
                                        slot < MAX_INDIRECT_TABLE,
                                        "indirect table element {slot} exceeds {MAX_INDIRECT_TABLE}"
                                    );
                                    indirect_table[slot] = fn_id;
                                }
                            }
                        }
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                bodies.push(body);
            }
            Payload::DataSection(reader) => {
                for data in reader {
                    let data = data?;
                    if let DataKind::Active {
                        memory_index: 0,
                        offset_expr,
                    } = data.kind
                        && !data.data.is_empty()
                    {
                        let dst = eval_const_u64(&offset_expr, &globals)? as u32;
                        data_segs.push(ActiveDataSeg {
                            dst_linear: dst,
                            bytes: data.data.to_vec(),
                        });
                    }
                }
            }
            _ => {}
        }
    }

    ensure!(
        bodies.len() == func_type_indices.len(),
        "Wasm code section count ({}) != function section count ({})",
        bodies.len(),
        func_type_indices.len()
    );

    Ok(ParsedWasm {
        sigs,
        canonical_type_ids,
        func_type_indices,
        initial_pages,
        max_pages,
        globals,
        indirect_table,
        exports,
        start_fn,
        bodies,
        data_segs,
    })
}

fn eval_const_u64(expr: &ConstExpr<'_>, globals: &[(SlotWidth, u64)]) -> Result<u64> {
    let mut stack = Vec::<u64>::new();
    let mut rdr = expr.get_operators_reader();
    while !rdr.eof() {
        match rdr.read()? {
            Operator::I32Const { value } => stack.push((value as u32) as u64),
            Operator::I64Const { value } => stack.push(value as u64),
            Operator::F32Const { value } => stack.push(u64::from(value.bits())),
            Operator::F64Const { value } => stack.push(value.bits()),
            Operator::GlobalGet { global_index } => {
                let &(_, v) = globals
                    .get(global_index as usize)
                    .context("const expr references out-of-range global")?;
                stack.push(v);
            }
            Operator::I32Add => {
                let (b, a) = (
                    stack.pop().unwrap_or(0) as u32,
                    stack.pop().unwrap_or(0) as u32,
                );
                stack.push(u64::from(a.wrapping_add(b)));
            }
            Operator::I32Sub => {
                let (b, a) = (
                    stack.pop().unwrap_or(0) as u32,
                    stack.pop().unwrap_or(0) as u32,
                );
                stack.push(u64::from(a.wrapping_sub(b)));
            }
            Operator::I32Mul => {
                let (b, a) = (
                    stack.pop().unwrap_or(0) as u32,
                    stack.pop().unwrap_or(0) as u32,
                );
                stack.push(u64::from(a.wrapping_mul(b)));
            }
            Operator::RefNull { .. } => stack.push(0xFFFF),
            Operator::RefFunc { function_index } => stack.push(u64::from(function_index)),
            Operator::End => break,
            other => bail!("unsupported Wasm constant expression operator {other:?}"),
        }
    }
    Ok(stack.pop().unwrap_or(0))
}

#[derive(Clone, Debug)]
enum Z80Inst {
    Bytes(Vec<u8>),
    Label(u32),
    Jump(u32),
    JumpIfZero(u32),
    JumpIfNonZero(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CtrlKind {
    Function,
    Block,
    Loop,
    If { has_else: bool, else_label: u32 },
}

#[derive(Clone, Debug)]
struct CtrlFrame {
    kind: CtrlKind,
    param_types: Vec<SlotWidth>,
    result_types: Vec<SlotWidth>,
    entry_bytes: u16,
    br_label: u32,
    unreachable: bool,
}

impl CtrlFrame {
    fn br_arity_bytes(&self) -> u16 {
        match self.kind {
            CtrlKind::Loop => self.param_types.iter().map(|w| w.bytes()).sum(),
            _ => self.result_types.iter().map(|w| w.bytes()).sum(),
        }
    }
}

struct FuncCompiler<'k> {
    kernel: &'k BTreeMap<String, u16>,
    sigs: &'k [FuncSig],
    canonical_type_ids: &'k [u16],
    func_type_indices: &'k [u32],
    globals: &'k [(SlotWidth, u64)],
    local_types: Vec<SlotWidth>,
    local_offsets: Vec<u16>,
    total_locals_bytes: u16,
    val_stack: Vec<SlotWidth>,
    ctrl_stack: Vec<CtrlFrame>,
    insts: Vec<Z80Inst>,
    next_label: u32,
}

impl<'k> FuncCompiler<'k> {
    fn helper(&self, name: &str) -> u16 {
        *self
            .kernel
            .get(name)
            .unwrap_or_else(|| panic!("missing Bank 0 Z80 kernel symbol {name:?}"))
    }

    fn alloc_label(&mut self) -> u32 {
        let id = self.next_label;
        self.next_label += 1;
        id
    }

    fn is_unreachable(&self) -> bool {
        self.ctrl_stack.last().is_some_and(|f| f.unreachable)
    }

    fn mark_unreachable(&mut self) {
        if let Some(top) = self.ctrl_stack.last_mut() {
            top.unreachable = true;
        }
    }

    fn stack_bytes(&self) -> u16 {
        self.total_locals_bytes + self.val_stack.iter().map(|w| w.bytes()).sum::<u16>()
    }

    fn set_stack_to(&mut self, target_bytes: u16, tail_types: &[SlotWidth]) {
        // Keep exact byte depth matching `target_bytes` + `tail_types`.
        let base_operands = target_bytes.saturating_sub(self.total_locals_bytes);
        self.val_stack.clear();
        let mut acc = 0u16;
        while acc + 4 <= base_operands {
            self.val_stack.push(SlotWidth::W32);
            acc += 4;
        }
        self.val_stack.extend_from_slice(tail_types);
    }

    fn push_type(&mut self, w: SlotWidth) {
        self.val_stack.push(w);
    }

    fn pop_type(&mut self) -> SlotWidth {
        self.val_stack.pop().unwrap_or(SlotWidth::W32)
    }

    fn emit_call_helper(&mut self, name: &str) {
        let addr = self.helper(name);
        let [lo, hi] = addr.to_le_bytes();
        self.insts.push(Z80Inst::Bytes(vec![0xCD, lo, hi]));
    }

    fn emit_i32_const(&mut self, v: i32) {
        let u = v as u32;
        if u == 0 {
            self.emit_call_helper("op_const_zero");
        } else if u <= 0xFF {
            let addr = self.helper("op_const_u8");
            let [lo, hi] = addr.to_le_bytes();
            self.insts
                .push(Z80Inst::Bytes(vec![0x3E, u as u8, 0xCD, lo, hi]));
        } else {
            let b = u.to_le_bytes();
            let addr = self.helper("op_push32");
            let [alo, ahi] = addr.to_le_bytes();
            self.insts.push(Z80Inst::Bytes(vec![
                0x21, b[0], b[1], // LD HL, lo16
                0x11, b[2], b[3], // LD DE, hi16
                0xCD, alo, ahi, // CALL op_push32
            ]));
        }
    }

    fn emit_mem_op(&mut self, offset: u64, helper_name: &str) -> Result<()> {
        let off32 = u32::try_from(offset).unwrap_or(u32::MAX);
        if off32 == 0 {
            self.emit_call_helper("op_off_zero");
        } else if off32 <= 0xFFFF {
            let [lo, hi] = (off32 as u16).to_le_bytes();
            let set16 = self.helper("op_set_off16").to_le_bytes();
            self.insts
                .push(Z80Inst::Bytes(vec![0x21, lo, hi, 0xCD, set16[0], set16[1]]));
        } else {
            let b = off32.to_le_bytes();
            let set32 = self.helper("op_set_off32").to_le_bytes();
            self.insts.push(Z80Inst::Bytes(vec![
                0x21, b[0], b[1], 0x11, b[2], b[3], 0xCD, set32[0], set32[1],
            ]));
        }
        self.emit_call_helper(helper_name);
        Ok(())
    }

    fn block_sig(
        &self,
        blockty: wasmparser::BlockType,
    ) -> Result<(Vec<SlotWidth>, Vec<SlotWidth>)> {
        match blockty {
            wasmparser::BlockType::Empty => Ok((Vec::new(), Vec::new())),
            wasmparser::BlockType::Type(vt) => Ok((Vec::new(), vec![SlotWidth::of(vt)?])),
            wasmparser::BlockType::FuncType(idx) => {
                let sig = self
                    .sigs
                    .get(idx as usize)
                    .context("block type index out of range")?;
                Ok((sig.params.clone(), sig.results.clone()))
            }
        }
    }

    fn target_frame(&self, relative_depth: u32) -> Result<&CtrlFrame> {
        let pos = self
            .ctrl_stack
            .len()
            .checked_sub(1 + relative_depth as usize)
            .context("branch relative_depth out of range")?;
        Ok(&self.ctrl_stack[pos])
    }

    fn emit_unwind_and_jump(&mut self, relative_depth: u32) -> Result<()> {
        let frame = self.target_frame(relative_depth)?.clone();
        let arity = frame.br_arity_bytes();
        let cur = self.stack_bytes();
        let want_after = frame.entry_bytes + arity;
        let drop_bytes = cur.saturating_sub(want_after);
        if drop_bytes > 0 {
            let [dlo, dhi] = drop_bytes.to_le_bytes();
            let unw = self.helper("op_unwind").to_le_bytes();
            self.insts.push(Z80Inst::Bytes(vec![
                0x0E,
                arity as u8, // LD C, arity
                0x11,
                dlo,
                dhi, // LD DE, drop_bytes
                0xCD,
                unw[0],
                unw[1], // CALL op_unwind
            ]));
        }
        self.insts.push(Z80Inst::Jump(frame.br_label));
        Ok(())
    }

    fn compile_op(&mut self, op: Operator<'_>, func_results_bytes: u16) -> Result<()> {
        // Handle structural control flow tokens even while inside an unreachable region!
        match op {
            Operator::Block { blockty } => {
                let (params, results) = self.block_sig(blockty)?;
                let p_bytes: u16 = params.iter().map(|w| w.bytes()).sum();
                let entry_bytes = self.stack_bytes().saturating_sub(p_bytes);
                let end_label = self.alloc_label();
                let unreach = self.is_unreachable();
                self.ctrl_stack.push(CtrlFrame {
                    kind: CtrlKind::Block,
                    param_types: params,
                    result_types: results,
                    entry_bytes,
                    br_label: end_label,
                    unreachable: unreach,
                });
                return Ok(());
            }
            Operator::Loop { blockty } => {
                let (params, results) = self.block_sig(blockty)?;
                let p_bytes: u16 = params.iter().map(|w| w.bytes()).sum();
                let entry_bytes = self.stack_bytes().saturating_sub(p_bytes);
                let loop_label = self.alloc_label();
                let unreach = self.is_unreachable();
                if !unreach {
                    self.insts.push(Z80Inst::Label(loop_label));
                }
                self.ctrl_stack.push(CtrlFrame {
                    kind: CtrlKind::Loop,
                    param_types: params,
                    result_types: results,
                    entry_bytes,
                    br_label: loop_label,
                    unreachable: unreach,
                });
                return Ok(());
            }
            Operator::If { blockty } => {
                let (params, results) = self.block_sig(blockty)?;
                let unreach = self.is_unreachable();
                let else_label = self.alloc_label();
                let end_label = self.alloc_label();
                if !unreach {
                    self.pop_type(); // cond i32
                    self.emit_call_helper("op_pop_bool");
                    self.insts.push(Z80Inst::JumpIfZero(else_label));
                }
                let p_bytes: u16 = params.iter().map(|w| w.bytes()).sum();
                let entry_bytes = self.stack_bytes().saturating_sub(p_bytes);
                self.ctrl_stack.push(CtrlFrame {
                    kind: CtrlKind::If {
                        has_else: false,
                        else_label,
                    },
                    param_types: params,
                    result_types: results,
                    entry_bytes,
                    br_label: end_label,
                    unreachable: unreach,
                });
                return Ok(());
            }
            Operator::Else => {
                let parent_unreach = self
                    .ctrl_stack
                    .len()
                    .checked_sub(2)
                    .is_some_and(|i| self.ctrl_stack[i].unreachable);
                let top = self
                    .ctrl_stack
                    .last_mut()
                    .context("else without enclosing if")?;
                let CtrlKind::If {
                    has_else,
                    else_label,
                } = &mut top.kind
                else {
                    bail!("else outside of if");
                };
                *has_else = true;
                let el = *else_label;
                let end_l = top.br_label;
                let was_unreach = top.unreachable;
                let entry_b = top.entry_bytes;
                let params = top.param_types.clone();
                top.unreachable = parent_unreach;
                if !was_unreach {
                    self.insts.push(Z80Inst::Jump(end_l));
                }
                if !parent_unreach {
                    self.insts.push(Z80Inst::Label(el));
                }
                self.set_stack_to(entry_b, &params);
                return Ok(());
            }
            Operator::End => {
                let frame = self.ctrl_stack.pop().context("unexpected End")?;
                if let CtrlKind::If {
                    has_else: false,
                    else_label,
                } = frame.kind
                {
                    self.insts.push(Z80Inst::Label(else_label));
                }
                if !matches!(frame.kind, CtrlKind::Loop) {
                    self.insts.push(Z80Inst::Label(frame.br_label));
                }
                if self.ctrl_stack.is_empty() {
                    let ep = self.helper("op_epilogue").to_le_bytes();
                    self.insts.push(Z80Inst::Bytes(vec![
                        0x0E,
                        func_results_bytes as u8, // LD C, results_bytes
                        0xC3,
                        ep[0],
                        ep[1], // JP op_epilogue
                    ]));
                } else {
                    self.set_stack_to(frame.entry_bytes, &frame.result_types);
                }
                return Ok(());
            }
            _ => {}
        }

        if self.is_unreachable() {
            return Ok(());
        }

        match op {
            Operator::Unreachable => {
                self.emit_call_helper("op_trap");
                self.mark_unreachable();
            }
            Operator::Nop => {}
            Operator::Br { relative_depth } => {
                self.emit_unwind_and_jump(relative_depth)?;
                self.mark_unreachable();
            }
            Operator::BrIf { relative_depth } => {
                self.pop_type();
                let frame = self.target_frame(relative_depth)?.clone();
                let arity = frame.br_arity_bytes();
                let cur = self.stack_bytes();
                let drop_bytes = cur.saturating_sub(frame.entry_bytes + arity);
                self.emit_call_helper("op_pop_bool");
                if drop_bytes == 0 {
                    self.insts.push(Z80Inst::JumpIfNonZero(frame.br_label));
                } else {
                    let skip = self.alloc_label();
                    self.insts.push(Z80Inst::JumpIfZero(skip));
                    self.emit_unwind_and_jump(relative_depth)?;
                    self.insts.push(Z80Inst::Label(skip));
                }
            }
            Operator::BrTable { targets } => {
                self.pop_type(); // selector i32
                let pop32 = self.helper("op_pop32").to_le_bytes();
                let sr_lo = crate::kernel::SCRATCH_R.to_le_bytes();
                let sr_hi = (crate::kernel::SCRATCH_R + 2).to_le_bytes();
                // Pop selector into DE:HL, store HL at SCRATCH_R, check DE == 0!
                let default_depth = targets.default();
                let default_stub = self.alloc_label();
                self.insts.push(Z80Inst::Bytes(vec![
                    0xCD, pop32[0], pop32[1], // CALL op_pop32
                    0x22, sr_lo[0], sr_lo[1], // LD (SCRATCH_R), HL
                    0xED, 0x53, sr_hi[0], sr_hi[1], // LD (SCRATCH_R+2), DE
                    0x7A, 0xB3, // LD A, D; OR E
                ]));
                self.insts.push(Z80Inst::JumpIfNonZero(default_stub));

                let mut arm_stubs = Vec::new();
                for (k, depth_res) in targets.targets().enumerate() {
                    let depth = depth_res?;
                    let stub = self.alloc_label();
                    arm_stubs.push((stub, depth));
                    let [klo, khi] = (k as u16).to_le_bytes();
                    self.insts.push(Z80Inst::Bytes(vec![
                        0x2A, sr_lo[0], sr_lo[1], // LD HL, (SCRATCH_R)
                        0x11, klo, khi, // LD DE, k
                        0xAF, 0xED, 0x52, // OR A; SBC HL, DE
                    ]));
                    self.insts.push(Z80Inst::JumpIfZero(stub));
                }
                self.insts.push(Z80Inst::Jump(default_stub));

                for (stub, depth) in arm_stubs {
                    self.insts.push(Z80Inst::Label(stub));
                    self.emit_unwind_and_jump(depth)?;
                }
                self.insts.push(Z80Inst::Label(default_stub));
                self.emit_unwind_and_jump(default_depth)?;
                self.mark_unreachable();
            }
            Operator::Return => {
                let func_depth = (self.ctrl_stack.len() - 1) as u32;
                self.emit_unwind_and_jump(func_depth)?;
                self.mark_unreachable();
            }
            Operator::Call { function_index } => {
                let ty_idx = *self
                    .func_type_indices
                    .get(function_index as usize)
                    .context("call function_index out of range")?;
                let sig = &self.sigs[ty_idx as usize];
                for _ in &sig.params {
                    self.pop_type();
                }
                for &r in &sig.results {
                    self.push_type(r);
                }
                let [flo, fhi] = (function_index as u16).to_le_bytes();
                let call_fn = self.helper("op_call").to_le_bytes();
                self.insts.push(Z80Inst::Bytes(vec![
                    0x11, flo, fhi, // LD DE, func_idx
                    0xCD, call_fn[0], call_fn[1], // CALL op_call
                ]));
            }
            Operator::CallIndirect { type_index, .. } => {
                self.pop_type(); // table index i32
                let sig = self
                    .sigs
                    .get(type_index as usize)
                    .context("call_indirect type_index out of range")?;
                let canon_id = self.canonical_type_ids[type_index as usize];
                for _ in &sig.params {
                    self.pop_type();
                }
                for &r in &sig.results {
                    self.push_type(r);
                }
                let [tlo, thi] = canon_id.to_le_bytes();
                let ci_fn = self.helper("op_call_indirect").to_le_bytes();
                self.insts.push(Z80Inst::Bytes(vec![
                    0x01, tlo, thi, // LD BC, canonical_type_id
                    0xCD, ci_fn[0], ci_fn[1], // CALL op_call_indirect
                ]));
            }
            Operator::Drop => match self.pop_type() {
                SlotWidth::W32 => self.emit_call_helper("op_drop32"),
                SlotWidth::W64 => self.emit_call_helper("op_drop64"),
            },
            Operator::Select | Operator::TypedSelect { .. } => {
                self.pop_type(); // cond i32
                let _v2 = self.pop_type();
                let v1 = self.pop_type();
                self.push_type(v1);
                match v1 {
                    SlotWidth::W32 => self.emit_call_helper("op_select32"),
                    SlotWidth::W64 => self.emit_call_helper("op_select64"),
                }
            }
            Operator::LocalGet { local_index } => {
                let idx = local_index as usize;
                let w = self.local_types[idx];
                let off = self.local_offsets[idx].to_le_bytes();
                let fn_name = match w {
                    SlotWidth::W32 => "op_local_get32",
                    SlotWidth::W64 => "op_local_get64",
                };
                let h = self.helper(fn_name).to_le_bytes();
                self.insts
                    .push(Z80Inst::Bytes(vec![0x01, off[0], off[1], 0xCD, h[0], h[1]]));
                self.push_type(w);
            }
            Operator::LocalSet { local_index } => {
                let idx = local_index as usize;
                let w = self.local_types[idx];
                let off = self.local_offsets[idx].to_le_bytes();
                self.pop_type();
                let fn_name = match w {
                    SlotWidth::W32 => "op_local_set32",
                    SlotWidth::W64 => "op_local_set64",
                };
                let h = self.helper(fn_name).to_le_bytes();
                self.insts
                    .push(Z80Inst::Bytes(vec![0x01, off[0], off[1], 0xCD, h[0], h[1]]));
            }
            Operator::LocalTee { local_index } => {
                let idx = local_index as usize;
                let w = self.local_types[idx];
                let off = self.local_offsets[idx].to_le_bytes();
                let fn_name = match w {
                    SlotWidth::W32 => "op_local_tee32",
                    SlotWidth::W64 => "op_local_tee64",
                };
                let h = self.helper(fn_name).to_le_bytes();
                self.insts
                    .push(Z80Inst::Bytes(vec![0x01, off[0], off[1], 0xCD, h[0], h[1]]));
            }
            Operator::GlobalGet { global_index } => {
                let idx = global_index as usize;
                let (w, _) = self.globals[idx];
                let addr = (GLOBALS_BASE + (idx as u16) * 8).to_le_bytes();
                let fn_name = match w {
                    SlotWidth::W32 => "op_global_get32",
                    SlotWidth::W64 => "op_global_get64",
                };
                let h = self.helper(fn_name).to_le_bytes();
                self.insts.push(Z80Inst::Bytes(vec![
                    0x21, addr[0], addr[1], 0xCD, h[0], h[1],
                ]));
                self.push_type(w);
            }
            Operator::GlobalSet { global_index } => {
                let idx = global_index as usize;
                let (w, _) = self.globals[idx];
                self.pop_type();
                let addr = (GLOBALS_BASE + (idx as u16) * 8).to_le_bytes();
                let fn_name = match w {
                    SlotWidth::W32 => "op_global_set32",
                    SlotWidth::W64 => "op_global_set64",
                };
                let h = self.helper(fn_name).to_le_bytes();
                self.insts.push(Z80Inst::Bytes(vec![
                    0x21, addr[0], addr[1], 0xCD, h[0], h[1],
                ]));
            }
            Operator::I32Const { value } => {
                self.emit_i32_const(value);
                self.push_type(SlotWidth::W32);
            }
            Operator::F32Const { value } => {
                self.emit_i32_const(value.bits() as i32);
                self.push_type(SlotWidth::W32);
            }
            Operator::I64Const { value } => {
                let u = value as u64;
                self.emit_i32_const((u & 0xFFFF_FFFF) as i32);
                self.emit_i32_const((u >> 32) as i32);
                self.push_type(SlotWidth::W64);
            }
            Operator::F64Const { value } => {
                let u = value.bits();
                self.emit_i32_const((u & 0xFFFF_FFFF) as i32);
                self.emit_i32_const((u >> 32) as i32);
                self.push_type(SlotWidth::W64);
            }

            // Memory Loads
            Operator::I32Load { memarg } | Operator::F32Load { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i32_load")?;
                self.push_type(SlotWidth::W32);
            }
            Operator::I32Load8S { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i32_load8_s")?;
                self.push_type(SlotWidth::W32);
            }
            Operator::I32Load8U { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i32_load8_u")?;
                self.push_type(SlotWidth::W32);
            }
            Operator::I32Load16S { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i32_load16_s")?;
                self.push_type(SlotWidth::W32);
            }
            Operator::I32Load16U { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i32_load16_u")?;
                self.push_type(SlotWidth::W32);
            }
            Operator::I64Load { memarg } | Operator::F64Load { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_load")?;
                self.push_type(SlotWidth::W64);
            }
            Operator::I64Load8S { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_load8_s")?;
                self.push_type(SlotWidth::W64);
            }
            Operator::I64Load8U { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_load8_u")?;
                self.push_type(SlotWidth::W64);
            }
            Operator::I64Load16S { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_load16_s")?;
                self.push_type(SlotWidth::W64);
            }
            Operator::I64Load16U { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_load16_u")?;
                self.push_type(SlotWidth::W64);
            }
            Operator::I64Load32S { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_load32_s")?;
                self.push_type(SlotWidth::W64);
            }
            Operator::I64Load32U { memarg } => {
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_load32_u")?;
                self.push_type(SlotWidth::W64);
            }

            // Memory Stores
            Operator::I32Store { memarg } | Operator::F32Store { memarg } => {
                self.pop_type();
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i32_store")?;
            }
            Operator::I32Store8 { memarg } => {
                self.pop_type();
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i32_store8")?;
            }
            Operator::I32Store16 { memarg } => {
                self.pop_type();
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i32_store16")?;
            }
            Operator::I64Store { memarg } | Operator::F64Store { memarg } => {
                self.pop_type();
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_store")?;
            }
            Operator::I64Store8 { memarg } => {
                self.pop_type();
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_store8")?;
            }
            Operator::I64Store16 { memarg } => {
                self.pop_type();
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_store16")?;
            }
            Operator::I64Store32 { memarg } => {
                self.pop_type();
                self.pop_type();
                self.emit_mem_op(memarg.offset, "op_i64_store32")?;
            }

            Operator::MemorySize { .. } => {
                self.emit_call_helper("op_memory_size");
                self.push_type(SlotWidth::W32);
            }
            Operator::MemoryGrow { .. } => {
                self.pop_type();
                self.emit_call_helper("op_memory_grow");
                self.push_type(SlotWidth::W32);
            }
            Operator::MemoryCopy { .. } => {
                self.pop_type();
                self.pop_type();
                self.pop_type();
                self.emit_call_helper("op_memory_copy");
            }
            Operator::MemoryFill { .. } => {
                self.pop_type();
                self.pop_type();
                self.pop_type();
                self.emit_call_helper("op_memory_fill");
            }
            Operator::DataDrop { .. } | Operator::ElemDrop { .. } => {}

            // Unary i32 -> i32
            Operator::I32Eqz => {
                self.pop_type();
                self.emit_call_helper("op_i32_eqz");
                self.push_type(SlotWidth::W32);
            }
            Operator::I32Clz => {
                self.pop_type();
                self.emit_call_helper("op_i32_clz");
                self.push_type(SlotWidth::W32);
            }
            Operator::I32Ctz => {
                self.pop_type();
                self.emit_call_helper("op_i32_ctz");
                self.push_type(SlotWidth::W32);
            }
            Operator::I32Popcnt => {
                self.pop_type();
                self.emit_call_helper("op_i32_popcnt");
                self.push_type(SlotWidth::W32);
            }
            Operator::I32Extend8S => {
                self.pop_type();
                self.emit_call_helper("op_i32_extend8_s");
                self.push_type(SlotWidth::W32);
            }
            Operator::I32Extend16S => {
                self.pop_type();
                self.emit_call_helper("op_i32_extend16_s");
                self.push_type(SlotWidth::W32);
            }

            // Binary (i32, i32) -> i32
            Operator::I32Eq
            | Operator::I32Ne
            | Operator::I32LtS
            | Operator::I32LtU
            | Operator::I32GtS
            | Operator::I32GtU
            | Operator::I32LeS
            | Operator::I32LeU
            | Operator::I32GeS
            | Operator::I32GeU
            | Operator::I32Add
            | Operator::I32Sub
            | Operator::I32Mul
            | Operator::I32DivS
            | Operator::I32DivU
            | Operator::I32RemS
            | Operator::I32RemU
            | Operator::I32And
            | Operator::I32Or
            | Operator::I32Xor
            | Operator::I32Shl
            | Operator::I32ShrS
            | Operator::I32ShrU
            | Operator::I32Rotl
            | Operator::I32Rotr => {
                self.pop_type();
                self.pop_type();
                let name = match op {
                    Operator::I32Eq => "op_i32_eq",
                    Operator::I32Ne => "op_i32_ne",
                    Operator::I32LtS => "op_i32_lt_s",
                    Operator::I32LtU => "op_i32_lt_u",
                    Operator::I32GtS => "op_i32_gt_s",
                    Operator::I32GtU => "op_i32_gt_u",
                    Operator::I32LeS => "op_i32_le_s",
                    Operator::I32LeU => "op_i32_le_u",
                    Operator::I32GeS => "op_i32_ge_s",
                    Operator::I32GeU => "op_i32_ge_u",
                    Operator::I32Add => "op_i32_add",
                    Operator::I32Sub => "op_i32_sub",
                    Operator::I32Mul => "op_i32_mul",
                    Operator::I32DivS => "op_i32_div_s",
                    Operator::I32DivU => "op_i32_div_u",
                    Operator::I32RemS => "op_i32_rem_s",
                    Operator::I32RemU => "op_i32_rem_u",
                    Operator::I32And => "op_i32_and",
                    Operator::I32Or => "op_i32_or",
                    Operator::I32Xor => "op_i32_xor",
                    Operator::I32Shl => "op_i32_shl",
                    Operator::I32ShrS => "op_i32_shr_s",
                    Operator::I32ShrU => "op_i32_shr_u",
                    Operator::I32Rotl => "op_i32_rotl",
                    Operator::I32Rotr => "op_i32_rotr",
                    _ => unreachable!(),
                };
                self.emit_call_helper(name);
                self.push_type(SlotWidth::W32);
            }

            // i64 -> i32 comparisons & wrap
            Operator::I64Eqz => {
                self.pop_type();
                self.emit_call_helper("op_i64_eqz");
                self.push_type(SlotWidth::W32);
            }
            Operator::I32WrapI64 => {
                self.pop_type();
                self.emit_call_helper("op_i32_wrap_i64");
                self.push_type(SlotWidth::W32);
            }
            Operator::I64Eq
            | Operator::I64Ne
            | Operator::I64LtS
            | Operator::I64LtU
            | Operator::I64GtS
            | Operator::I64GtU
            | Operator::I64LeS
            | Operator::I64LeU
            | Operator::I64GeS
            | Operator::I64GeU => {
                self.pop_type();
                self.pop_type();
                let name = match op {
                    Operator::I64Eq => "op_i64_eq",
                    Operator::I64Ne => "op_i64_ne",
                    Operator::I64LtS => "op_i64_lt_s",
                    Operator::I64LtU => "op_i64_lt_u",
                    Operator::I64GtS => "op_i64_gt_s",
                    Operator::I64GtU => "op_i64_gt_u",
                    Operator::I64LeS => "op_i64_le_s",
                    Operator::I64LeU => "op_i64_le_u",
                    Operator::I64GeS => "op_i64_ge_s",
                    Operator::I64GeU => "op_i64_ge_u",
                    _ => unreachable!(),
                };
                self.emit_call_helper(name);
                self.push_type(SlotWidth::W32);
            }

            // Unary i64 -> i64 & i32 -> i64 extensions
            Operator::I64ExtendI32S => {
                self.pop_type();
                self.emit_call_helper("op_i64_extend_i32_s");
                self.push_type(SlotWidth::W64);
            }
            Operator::I64ExtendI32U => {
                self.pop_type();
                self.emit_call_helper("op_i64_extend_i32_u");
                self.push_type(SlotWidth::W64);
            }
            Operator::I64Clz
            | Operator::I64Ctz
            | Operator::I64Popcnt
            | Operator::I64Extend8S
            | Operator::I64Extend16S
            | Operator::I64Extend32S => {
                self.pop_type();
                let name = match op {
                    Operator::I64Clz => "op_i64_clz",
                    Operator::I64Ctz => "op_i64_ctz",
                    Operator::I64Popcnt => "op_i64_popcnt",
                    Operator::I64Extend8S => "op_i64_extend8_s",
                    Operator::I64Extend16S => "op_i64_extend16_s",
                    Operator::I64Extend32S => "op_i64_extend32_s",
                    _ => unreachable!(),
                };
                self.emit_call_helper(name);
                self.push_type(SlotWidth::W64);
            }

            // Binary (i64, i64) -> i64
            Operator::I64Add
            | Operator::I64Sub
            | Operator::I64Mul
            | Operator::I64DivS
            | Operator::I64DivU
            | Operator::I64RemS
            | Operator::I64RemU
            | Operator::I64And
            | Operator::I64Or
            | Operator::I64Xor
            | Operator::I64Shl
            | Operator::I64ShrS
            | Operator::I64ShrU
            | Operator::I64Rotl
            | Operator::I64Rotr => {
                self.pop_type();
                self.pop_type();
                let name = match op {
                    Operator::I64Add => "op_i64_add",
                    Operator::I64Sub => "op_i64_sub",
                    Operator::I64Mul => "op_i64_mul",
                    Operator::I64DivS => "op_i64_div_s",
                    Operator::I64DivU => "op_i64_div_u",
                    Operator::I64RemS => "op_i64_rem_s",
                    Operator::I64RemU => "op_i64_rem_u",
                    Operator::I64And => "op_i64_and",
                    Operator::I64Or => "op_i64_or",
                    Operator::I64Xor => "op_i64_xor",
                    Operator::I64Shl => "op_i64_shl",
                    Operator::I64ShrS => "op_i64_shr_s",
                    Operator::I64ShrU => "op_i64_shr_u",
                    Operator::I64Rotl => "op_i64_rotl",
                    Operator::I64Rotr => "op_i64_rotr",
                    _ => unreachable!(),
                };
                self.emit_call_helper(name);
                self.push_type(SlotWidth::W64);
            }

            // Zero-cost bit reinterpretations & float sign-bit ops
            Operator::I32ReinterpretF32 | Operator::F32ReinterpretI32 => {
                self.pop_type();
                self.push_type(SlotWidth::W32);
            }
            Operator::I64ReinterpretF64 | Operator::F64ReinterpretI64 => {
                self.pop_type();
                self.push_type(SlotWidth::W64);
            }
            Operator::F32Abs => {
                self.pop_type();
                self.emit_call_helper("op_f32_abs");
                self.push_type(SlotWidth::W32);
            }
            Operator::F32Neg => {
                self.pop_type();
                self.emit_call_helper("op_f32_neg");
                self.push_type(SlotWidth::W32);
            }
            Operator::F32Copysign => {
                self.pop_type();
                self.pop_type();
                self.emit_call_helper("op_f32_copysign");
                self.push_type(SlotWidth::W32);
            }
            Operator::F64Abs => {
                self.pop_type();
                self.emit_call_helper("op_f64_abs");
                self.push_type(SlotWidth::W64);
            }
            Operator::F64Neg => {
                self.pop_type();
                self.emit_call_helper("op_f64_neg");
                self.push_type(SlotWidth::W64);
            }
            Operator::F64Copysign => {
                self.pop_type();
                self.pop_type();
                self.emit_call_helper("op_f64_copysign");
                self.push_type(SlotWidth::W64);
            }

            // Dead-branch fallback for any unreached float arithmetic pulled in by unused formatting/JSON code:
            // maintains exact compile-time stack typing and emits a runtime trap if ever executed.
            other => {
                if let Some((pops, push)) = dead_float_stack_effect(&other) {
                    for _ in 0..pops {
                        self.pop_type();
                    }
                    if let Some(w) = push {
                        self.push_type(w);
                    }
                    self.emit_call_helper("op_trap");
                } else {
                    bail!("unsupported WebAssembly instruction on Z80 target: {other:?}");
                }
            }
        }
        Ok(())
    }
}

fn dead_float_stack_effect(op: &Operator<'_>) -> Option<(usize, Option<SlotWidth>)> {
    use SlotWidth::{W32, W64};
    match op {
        Operator::F32Eq
        | Operator::F32Ne
        | Operator::F32Lt
        | Operator::F32Gt
        | Operator::F32Le
        | Operator::F32Ge
        | Operator::F64Eq
        | Operator::F64Ne
        | Operator::F64Lt
        | Operator::F64Gt
        | Operator::F64Le
        | Operator::F64Ge => Some((2, Some(W32))),
        Operator::F32Ceil
        | Operator::F32Floor
        | Operator::F32Trunc
        | Operator::F32Nearest
        | Operator::F32Sqrt
        | Operator::F32ConvertI32S
        | Operator::F32ConvertI32U
        | Operator::F32ConvertI64S
        | Operator::F32ConvertI64U
        | Operator::F32DemoteF64 => Some((1, Some(W32))),
        Operator::F32Add
        | Operator::F32Sub
        | Operator::F32Mul
        | Operator::F32Div
        | Operator::F32Min
        | Operator::F32Max => Some((2, Some(W32))),
        Operator::F64Ceil
        | Operator::F64Floor
        | Operator::F64Trunc
        | Operator::F64Nearest
        | Operator::F64Sqrt
        | Operator::F64ConvertI32S
        | Operator::F64ConvertI32U
        | Operator::F64ConvertI64S
        | Operator::F64ConvertI64U
        | Operator::F64PromoteF32 => Some((1, Some(W64))),
        Operator::F64Add
        | Operator::F64Sub
        | Operator::F64Mul
        | Operator::F64Div
        | Operator::F64Min
        | Operator::F64Max => Some((2, Some(W64))),
        Operator::I32TruncF32S
        | Operator::I32TruncF32U
        | Operator::I32TruncF64S
        | Operator::I32TruncF64U
        | Operator::I32TruncSatF32S
        | Operator::I32TruncSatF32U
        | Operator::I32TruncSatF64S
        | Operator::I32TruncSatF64U => Some((1, Some(W32))),
        Operator::I64TruncF32S
        | Operator::I64TruncF32U
        | Operator::I64TruncF64S
        | Operator::I64TruncF64U
        | Operator::I64TruncSatF32S
        | Operator::I64TruncSatF32U
        | Operator::I64TruncSatF64S
        | Operator::I64TruncSatF64U => Some((1, Some(W64))),
        _ => None,
    }
}

struct CompiledFunc {
    insts: Vec<Z80Inst>,
    params_bytes: u16,
    zero_locals_bytes: u16,
    results_bytes: u8,
}

fn compile_function(
    idx: usize,
    body: &FunctionBody<'_>,
    parsed: &ParsedWasm<'_>,
    kernel_labels: &BTreeMap<String, u16>,
) -> Result<CompiledFunc> {
    let ty_idx = parsed.func_type_indices[idx] as usize;
    let sig = &parsed.sigs[ty_idx];

    let mut local_types = sig.params.clone();
    let mut locals_reader = body.get_locals_reader()?;
    for _ in 0..locals_reader.get_count() {
        let (count, vt) = locals_reader.read()?;
        let w = SlotWidth::of(vt)?;
        for _ in 0..count {
            local_types.push(w);
        }
    }

    let mut local_offsets = Vec::with_capacity(local_types.len());
    let mut running = 0u16;
    for &w in &local_types {
        local_offsets.push(running);
        running = running
            .checked_add(w.bytes())
            .context("Wasm function locals exceed 64 KiB")?;
    }
    let params_bytes = sig.params_bytes();
    let zero_locals_bytes = running - params_bytes;
    let results_bytes = sig.results_bytes();

    let mut fc = FuncCompiler {
        kernel: kernel_labels,
        sigs: &parsed.sigs,
        canonical_type_ids: &parsed.canonical_type_ids,
        func_type_indices: &parsed.func_type_indices,
        globals: &parsed.globals,
        local_types,
        local_offsets,
        total_locals_bytes: running,
        val_stack: Vec::new(),
        ctrl_stack: Vec::new(),
        insts: Vec::new(),
        next_label: 0,
    };

    let fn_end_label = fc.alloc_label();
    fc.ctrl_stack.push(CtrlFrame {
        kind: CtrlKind::Function,
        param_types: Vec::new(),
        result_types: sig.results.clone(),
        entry_bytes: running,
        br_label: fn_end_label,
        unreachable: false,
    });

    let mut ops = body.get_operators_reader()?;
    while !ops.eof() {
        let op = ops.read()?;
        fc.compile_op(op, results_bytes)?;
    }

    Ok(CompiledFunc {
        insts: fc.insts,
        params_bytes,
        zero_locals_bytes,
        results_bytes: results_bytes as u8,
    })
}

fn single_bank_size(insts: &[Z80Inst]) -> usize {
    insts
        .iter()
        .map(|i| match i {
            Z80Inst::Bytes(b) => b.len(),
            Z80Inst::Label(_) => 0,
            Z80Inst::Jump(_) | Z80Inst::JumpIfZero(_) | Z80Inst::JumpIfNonZero(_) => 3,
        })
        .sum()
}

type CodeLayout = (Vec<[u8; BANK_SIZE]>, Vec<(u8, u16)>);

/// Places all compiled Z80 functions across 16 KiB ROM code banks (`first_code_bank..`),
/// returning `(code_banks, per_func_entry: Vec<(u8, u16)>)`.
fn layout_code_banks(
    funcs: &[CompiledFunc],
    first_code_bank: u8,
    op_far_jump: u16,
) -> Result<CodeLayout> {
    let mut banks: Vec<[u8; BANK_SIZE]> = vec![[0u8; BANK_SIZE]];
    let mut cur_used = 0usize;
    let mut entries = Vec::with_capacity(funcs.len());
    let [fj_lo, fj_hi] = op_far_jump.to_le_bytes();

    for cf in funcs {
        let sb_len = single_bank_size(&cf.insts);
        if sb_len <= BANK_SIZE {
            if cur_used + sb_len > BANK_SIZE {
                banks.push([0u8; BANK_SIZE]);
                cur_used = 0;
            }
            let bank_num = first_code_bank
                .checked_add((banks.len() - 1) as u8)
                .context("ROM exceeded 256 16 KiB banks (4 MiB)")?;
            let entry_addr = 0x4000u16 + (cur_used as u16);
            entries.push((bank_num, entry_addr));

            let mut label_addrs = BTreeMap::<u32, u16>::new();
            let mut pc = entry_addr;
            for inst in &cf.insts {
                match inst {
                    Z80Inst::Bytes(b) => pc = pc.wrapping_add(b.len() as u16),
                    Z80Inst::Label(id) => {
                        label_addrs.insert(*id, pc);
                    }
                    Z80Inst::Jump(_) | Z80Inst::JumpIfZero(_) | Z80Inst::JumpIfNonZero(_) => {
                        pc = pc.wrapping_add(3);
                    }
                }
            }

            let bank_buf = banks.last_mut().unwrap();
            for inst in &cf.insts {
                match inst {
                    Z80Inst::Bytes(b) => {
                        bank_buf[cur_used..cur_used + b.len()].copy_from_slice(b);
                        cur_used += b.len();
                    }
                    Z80Inst::Label(_) => {}
                    Z80Inst::Jump(id) => {
                        let t = label_addrs[id].to_le_bytes();
                        bank_buf[cur_used..cur_used + 3].copy_from_slice(&[0xC3, t[0], t[1]]);
                        cur_used += 3;
                    }
                    Z80Inst::JumpIfZero(id) => {
                        let t = label_addrs[id].to_le_bytes();
                        bank_buf[cur_used..cur_used + 3].copy_from_slice(&[0xCA, t[0], t[1]]);
                        cur_used += 3;
                    }
                    Z80Inst::JumpIfNonZero(id) => {
                        let t = label_addrs[id].to_le_bytes();
                        bank_buf[cur_used..cur_used + 3].copy_from_slice(&[0xC2, t[0], t[1]]);
                        cur_used += 3;
                    }
                }
            }
        } else {
            // Multi-bank oversized function (> 16 KiB): split cleanly across consecutive 16 KiB banks with 8-byte bank-hop footer!
            if cur_used > 0 {
                banks.push([0u8; BANK_SIZE]);
                cur_used = 0;
            }
            let start_idx = banks.len() - 1;
            let entry_bank = first_code_bank
                .checked_add(start_idx as u8)
                .context("ROM exceeded 256 banks")?;
            entries.push((entry_bank, 0x4000));

            const FOOTER_LEN: usize = 8; // LD A, next_bank (2); LD HL, 0x4000 (3); JP op_far_jump (3)
            let far_inst_len = |inst: &Z80Inst| -> usize {
                match inst {
                    Z80Inst::Bytes(b) => b.len(),
                    Z80Inst::Label(_) => 0,
                    Z80Inst::Jump(_) => 8,
                    Z80Inst::JumpIfZero(_) | Z80Inst::JumpIfNonZero(_) => 10,
                }
            };

            // Pass 1: assign each instruction/label to `(bank_num, addr_in_slot1)`
            let mut label_far = BTreeMap::<u32, (u8, u16)>::new();
            let mut sim_bank_offset = 0usize;
            let mut sim_used = 0usize;
            for inst in &cf.insts {
                let ilen = far_inst_len(inst);
                if ilen > 0 && sim_used + ilen + FOOTER_LEN > BANK_SIZE {
                    sim_bank_offset += 1;
                    sim_used = 0;
                }
                let bnum = entry_bank
                    .checked_add(sim_bank_offset as u8)
                    .context("ROM exceeded 256 banks")?;
                if let Z80Inst::Label(id) = inst {
                    label_far.insert(*id, (bnum, 0x4000 + sim_used as u16));
                }
                sim_used += ilen;
            }

            // Pass 2: emit instructions and bank-hop footers
            for inst in &cf.insts {
                let ilen = far_inst_len(inst);
                if ilen > 0 && cur_used + ilen + FOOTER_LEN > BANK_SIZE {
                    let next_bank = first_code_bank
                        .checked_add(banks.len() as u8)
                        .context("ROM exceeded 256 banks")?;
                    let buf = banks.last_mut().unwrap();
                    buf[cur_used..cur_used + FOOTER_LEN]
                        .copy_from_slice(&[0x3E, next_bank, 0x21, 0x00, 0x40, 0xC3, fj_lo, fj_hi]);
                    banks.push([0u8; BANK_SIZE]);
                    cur_used = 0;
                }
                let buf = banks.last_mut().unwrap();
                match inst {
                    Z80Inst::Bytes(b) => {
                        buf[cur_used..cur_used + b.len()].copy_from_slice(b);
                        cur_used += b.len();
                    }
                    Z80Inst::Label(_) => {}
                    Z80Inst::Jump(id) => {
                        let (tb, ta) = label_far[id];
                        let [alo, ahi] = ta.to_le_bytes();
                        buf[cur_used..cur_used + 8]
                            .copy_from_slice(&[0x3E, tb, 0x21, alo, ahi, 0xC3, fj_lo, fj_hi]);
                        cur_used += 8;
                    }
                    Z80Inst::JumpIfZero(id) => {
                        let (tb, ta) = label_far[id];
                        let [alo, ahi] = ta.to_le_bytes();
                        // JR NZ, +8 (0x20, 0x08); LD A, tb; LD HL, ta; JP op_far_jump
                        buf[cur_used..cur_used + 10].copy_from_slice(&[
                            0x20, 0x08, 0x3E, tb, 0x21, alo, ahi, 0xC3, fj_lo, fj_hi,
                        ]);
                        cur_used += 10;
                    }
                    Z80Inst::JumpIfNonZero(id) => {
                        let (tb, ta) = label_far[id];
                        let [alo, ahi] = ta.to_le_bytes();
                        // JR Z, +8 (0x28, 0x08); LD A, tb; LD HL, ta; JP op_far_jump
                        buf[cur_used..cur_used + 10].copy_from_slice(&[
                            0x28, 0x08, 0x3E, tb, 0x21, alo, ahi, 0xC3, fj_lo, fj_hi,
                        ]);
                        cur_used += 10;
                    }
                }
            }
        }
    }

    Ok((banks, entries))
}

fn assemble_rom(
    parsed: &ParsedWasm<'_>,
    bank0: &KernelBank0,
    region: SmsRegion,
    product_code: u16,
    version: u8,
) -> Result<Vec<u8>> {
    let mut compiled = Vec::with_capacity(parsed.bodies.len());
    for (i, body) in parsed.bodies.iter().enumerate() {
        compiled.push(compile_function(i, body, parsed, &bank0.labels)?);
    }

    // Number of 16 KiB Function Directory banks needed (`2048` entries per bank, at least 1 bank).
    let dir_banks_count = compiled.len().max(1).div_ceil(2048);
    let first_code_bank = FUNC_DIR_FIRST_BANK
        .checked_add(dir_banks_count as u8)
        .context("too many function directory banks")?;

    let op_far_jump = bank0.labels["op_far_jump"];
    let (code_banks, entries) = layout_code_banks(&compiled, first_code_bank, op_far_jump)?;

    // Pack Active Data Segments into 16 KiB ROM data banks after `code_banks`!
    let first_data_bank = first_code_bank
        .checked_add(code_banks.len() as u8)
        .context("ROM exceeded 256 banks before data segments")?;
    let mut data_banks: Vec<[u8; BANK_SIZE]> = Vec::new();
    let mut data_bank_used = BANK_SIZE;
    let mut data_descs: Vec<(u8, u16, u16, u32)> = Vec::new();

    for seg in &parsed.data_segs {
        let mut cursor = 0usize;
        while cursor < seg.bytes.len() {
            if data_bank_used == BANK_SIZE {
                data_banks.push([0u8; BANK_SIZE]);
                data_bank_used = 0;
            }
            let dst_lin = seg.dst_linear + (cursor as u32);
            let rom_room = BANK_SIZE - data_bank_used;
            let ram_room = BANK_SIZE - ((dst_lin as usize) % BANK_SIZE);
            let take = rom_room.min(ram_room).min(seg.bytes.len() - cursor);
            let dbank = first_data_bank
                .checked_add((data_banks.len() - 1) as u8)
                .context("ROM exceeded 256 banks (4 MiB) in data segments")?;
            let src_addr = 0x4000u16 + (data_bank_used as u16);
            data_banks.last_mut().unwrap()[data_bank_used..data_bank_used + take]
                .copy_from_slice(&seg.bytes[cursor..cursor + take]);
            data_descs.push((dbank, src_addr, take as u16, dst_lin));
            data_bank_used += take;
            cursor += take;
        }
    }

    let max_descs = (usize::from(HEADER_OFFSET as u16 - BOOT_DATA_SEGS) / 12).saturating_sub(1);
    ensure!(
        data_descs.len() <= max_descs,
        "Wasm active data requires {} descriptors (max {max_descs})",
        data_descs.len()
    );

    // Build Bank 1 (`META_BANK = 1`): func_type_ids + indirect_table + BOOT_INIT + globals + data_descs
    let mut bank1 = [0u8; BANK_SIZE];
    for (i, &ty_idx) in parsed.func_type_indices.iter().enumerate() {
        let canon = parsed.canonical_type_ids[ty_idx as usize];
        let off = usize::from(FUNC_TYPES_BASE - 0x4000) + i * 2;
        bank1[off..off + 2].copy_from_slice(&canon.to_le_bytes());
    }
    for (i, &fn_id) in parsed.indirect_table.iter().enumerate() {
        let off = usize::from(INDIRECT_TABLE_BASE - 0x4000) + i * 2;
        bank1[off..off + 2].copy_from_slice(&fn_id.to_le_bytes());
    }
    let init_off = usize::from(BOOT_INIT_BASE - 0x4000);
    bank1[init_off..init_off + 2].copy_from_slice(&parsed.initial_pages.to_le_bytes());
    bank1[init_off + 2..init_off + 4].copy_from_slice(&parsed.max_pages.to_le_bytes());
    bank1[init_off + 4..init_off + 6].copy_from_slice(&(parsed.globals.len() as u16).to_le_bytes());

    let glob_off = usize::from(BOOT_GLOBALS_INIT - 0x4000);
    for (i, &(_, val)) in parsed.globals.iter().enumerate() {
        let at = glob_off + i * 8;
        bank1[at..at + 8].copy_from_slice(&val.to_le_bytes());
    }

    let seg_off = usize::from(BOOT_DATA_SEGS - 0x4000);
    for (i, &(dbank, src_addr, chunk_len, dst_lin)) in data_descs.iter().enumerate() {
        let at = seg_off + i * 12;
        bank1[at] = dbank;
        bank1[at + 1] = 0;
        bank1[at + 2..at + 4].copy_from_slice(&src_addr.to_le_bytes());
        bank1[at + 4..at + 6].copy_from_slice(&chunk_len.to_le_bytes());
        bank1[at + 6..at + 8].copy_from_slice(&0u16.to_le_bytes());
        bank1[at + 8..at + 12].copy_from_slice(&dst_lin.to_le_bytes());
    }

    // Build Function Directory Banks (`Banks 2 .. 2 + dir_banks_count`)
    let mut dir_banks = vec![[0u8; BANK_SIZE]; dir_banks_count];
    for (i, (cf, &(cbank, caddr))) in compiled.iter().zip(&entries).enumerate() {
        let db = i / 2048;
        let off = (i % 2048) * 8;
        let slot = &mut dir_banks[db][off..off + 8];
        slot[0] = cbank;
        slot[1] = cf.results_bytes;
        slot[2..4].copy_from_slice(&caddr.to_le_bytes());
        slot[4..6].copy_from_slice(&cf.params_bytes.to_le_bytes());
        slot[6..8].copy_from_slice(&cf.zero_locals_bytes.to_le_bytes());
    }

    // Concatenate all ROM banks, pad to cartridge boundary, and stamp `"TMR SEGA"` BIOS header & checksum!
    let total_used_banks = 2 + dir_banks.len() + code_banks.len() + data_banks.len();
    let rom_len = padded_rom_len(total_used_banks);
    let mut rom = vec![0u8; rom_len];
    rom[..BANK_SIZE].copy_from_slice(&bank0.bytes);
    rom[BANK_SIZE..2 * BANK_SIZE].copy_from_slice(&bank1);
    let mut cursor = 2 * BANK_SIZE;
    for b in &dir_banks {
        rom[cursor..cursor + BANK_SIZE].copy_from_slice(b);
        cursor += BANK_SIZE;
    }
    for b in &code_banks {
        rom[cursor..cursor + BANK_SIZE].copy_from_slice(b);
        cursor += BANK_SIZE;
    }
    for b in &data_banks {
        rom[cursor..cursor + BANK_SIZE].copy_from_slice(b);
        cursor += BANK_SIZE;
    }

    stamp_tmr_sega_header(&mut rom, region, product_code, version);
    Ok(rom)
}

/// Compiles a staged game `.wasm` module exporting `sms_abi_ptr`, `sms_init`, and `sms_step` into a bootable `.sms` cartridge ROM.
pub fn compile_game_wasm_to_sms_rom(
    wasm: &[u8],
    region: SmsRegion,
    product_code: u16,
    version: u8,
    seed: u32,
) -> Result<Vec<u8>> {
    let parsed = parse_wasm(wasm)?;
    let abi_ptr_fn = *parsed
        .exports
        .get("sms_abi_ptr")
        .context("staged Wasm module is missing export `sms_abi_ptr`")?;
    let init_fn = *parsed
        .exports
        .get("sms_init")
        .context("staged Wasm module is missing export `sms_init`")?;
    let step_fn = *parsed
        .exports
        .get("sms_step")
        .context("staged Wasm module is missing export `sms_step`")?;
    let bank0 = build_bank0(&BootMode::GameCartridge {
        start_fn: parsed.start_fn,
        abi_ptr_fn,
        init_fn,
        step_fn,
        seed,
    })?;
    assemble_rom(&parsed, &bank0, region, product_code, version)
}

/// Compiles any self-contained `.wasm` module into a test `.sms` ROM that calls `export_fn(args..)` on boot
/// and writes its `i32` result to `TEST_RESULT_ADDR` (`0xC030`).
pub fn compile_wasm_test_rom(
    wasm: &[u8],
    export_fn: &str,
    args: &[i32],
    region: SmsRegion,
) -> Result<Vec<u8>> {
    let parsed = parse_wasm(wasm)?;
    let target_fn = *parsed
        .exports
        .get(export_fn)
        .with_context(|| format!("Wasm module has no function export {export_fn:?}"))?;
    let bank0 = build_bank0(&BootMode::TestCall {
        start_fn: parsed.start_fn,
        target_fn,
        args: args.to_vec(),
    })?;
    assemble_rom(&parsed, &bank0, region, 1, 0)
}
