//! Ahead-of-Time (AOT) WebAssembly-to-CP1610 machine-code compiler and multi-window Intellivision ROM linker.

use crate::cp1610::{Assembler, Cond, Reg};
use crate::emu::{BANKED_RAM_START, PAGED_ROM_PAGES, PAGED_ROM_START, PAGED_ROM_WORDS};
use crate::rom::{RomImage, RomSegment};
use crate::runtime::emit_kernel_and_runtime;
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
use wasmparser::{
    BlockType, CompositeInnerType, ConstExpr, ElementItems, ElementKind, ExternalKind, FuncType,
    GlobalType, Operator, Parser, Payload, ValType,
};

/// Fixed unbanked Intellivision Cartridge ROM windows (`(start_addr, word_capacity)`), holding the `$5000` EXEC
/// header, VBlank STIC/PSG ISR, shared `rt_*` helpers, indirect call table, and banked RAM initialization spans.
const FIXED_ROM_WINDOWS: [(u16, usize); 4] = [
    (0x5000, 0x2000), // $5000..=$6FFF (8K words)
    (0x7000, 0x1000), // $7000..=$7FFF (4K words)
    (0x2000, 0x1000), // $2000..=$2FFF (4K words)
    (0x4000, 0x1000), // $4000..=$4FFF (4K words)
];

/// Cartridge 16-bit Read/Write RAM region (`$8000..=$9EFF`: globals/locals/VSP, 64-bank `$8800..=$97FF` Wasm memory, STIC shadow, page/bank regs `$9EFE..=$9EFF`).
const CART_RAM_RANGE: (u16, u16) = (0x8000, 0x9EFF);
const MAX_WASM_MEM_BYTES: usize = 524_288; // 8 Wasm 64 KiB pages = 512 KiB

#[derive(Clone, Debug)]
struct GlobalSlot {
    ty: ValType,
    word_offset: u16,
    init_words: Vec<u16>,
}

#[derive(Clone, Debug)]
struct DataInit {
    offset: usize,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
struct CodeBody {
    locals: Vec<ValType>,
    ops: Vec<SimpleOp>,
}

/// Owned representation of parsed Wasm operators so each function compiles cleanly without lifetime ties.
#[derive(Clone, Debug)]
enum SimpleOp {
    Unreachable,
    Nop,
    Block(BlockType),
    Loop(BlockType),
    If(BlockType),
    Else,
    End,
    Br(u32),
    BrIf(u32),
    BrTable {
        targets: Vec<u32>,
        default: u32,
    },
    Return,
    Call(u32),
    CallIndirect(u32),
    Drop,
    Select,
    LocalGet(u32),
    LocalSet(u32),
    LocalTee(u32),
    GlobalGet(u32),
    GlobalSet(u32),
    MemLoad {
        helper: &'static str,
        offset: u32,
        res: ValType,
    },
    MemStore {
        helper: &'static str,
        offset: u32,
    },
    MemorySize,
    MemoryGrow,
    MemoryCopy,
    MemoryFill,
    I32Const(i32),
    I64Const(i64),
    Unary32(&'static str),
    Binary32(&'static str),
    Unary64To32(&'static str),
    Binary64To32(&'static str),
    Unary64(&'static str),
    Binary64(&'static str),
    I32WrapI64,
    I64ExtendI32S,
    I64ExtendI32U,
}

/// Parses a standalone `#![no_std]` WebAssembly binary and AOT-compiles it into a self-contained [`RomImage`].
#[allow(clippy::too_many_lines)]
pub fn compile_wasm_to_rom(wasm_bytes: &[u8], title: &str, year: u16) -> Result<RomImage> {
    let mut types: Vec<FuncType> = Vec::new();
    let mut func_type_indices: Vec<u32> = Vec::new();
    let mut globals: Vec<GlobalSlot> = Vec::new();
    let mut next_global_word: u16 = 0;
    let mut exports: BTreeMap<String, u32> = BTreeMap::new();
    let mut table_size: usize = 0;
    let mut elem_segments: Vec<(usize, Vec<u32>)> = Vec::new();
    let mut data_segments: Vec<DataInit> = Vec::new();
    let mut bodies: Vec<CodeBody> = Vec::new();
    let mut initial_mem_pages: u16 = 1;

    for payload in Parser::new(0).parse_all(wasm_bytes) {
        match payload.context("parsing WebAssembly module")? {
            Payload::TypeSection(reader) => {
                for rec_group in reader {
                    let group = rec_group?;
                    for sub in group.into_types() {
                        match sub.composite_type.inner {
                            CompositeInnerType::Func(ft) => types.push(ft),
                            other => bail!("unsupported Wasm composite type: {other:?}"),
                        }
                    }
                }
            }
            Payload::ImportSection(reader) => {
                if let Some(imp) = reader.into_iter().next() {
                    let imp = imp?;
                    bail!(
                        "Intellivision cartridge Wasm module must have zero host imports, found {}::{}",
                        imp.module,
                        imp.name
                    );
                }
            }
            Payload::FunctionSection(reader) => {
                for idx in reader {
                    func_type_indices.push(idx?);
                }
            }
            Payload::TableSection(reader) => {
                for tbl in reader {
                    let tbl = tbl?;
                    table_size = table_size.max(tbl.ty.initial as usize);
                }
            }
            Payload::MemorySection(reader) => {
                for mem in reader {
                    let mem = mem?;
                    ensure!(
                        !mem.memory64,
                        "64-bit WebAssembly memory is not supported on CP1610"
                    );
                    ensure!(
                        mem.initial <= 8,
                        "Wasm initial memory ({} pages = {} KiB) exceeds 512 KiB banked Cartridge RAM limit",
                        mem.initial,
                        mem.initial * 64
                    );
                    initial_mem_pages = (mem.initial as u16).max(1);
                }
            }
            Payload::GlobalSection(reader) => {
                for glob in reader {
                    let glob = glob?;
                    let words = eval_const_words(&glob.ty, &glob.init_expr, &globals)?;
                    let width = val_words(glob.ty.content_type)?;
                    ensure!(
                        usize::from(next_global_word) + width <= 128,
                        "Wasm module exceeds 128-word Cartridge RAM global table"
                    );
                    globals.push(GlobalSlot {
                        ty: glob.ty.content_type,
                        word_offset: next_global_word,
                        init_words: words,
                    });
                    next_global_word += width as u16;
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
            Payload::ElementSection(reader) => {
                for elem in reader {
                    let elem = elem?;
                    if let ElementKind::Active { offset_expr, .. } = elem.kind {
                        let base = eval_const_i32(&offset_expr, &globals)? as usize;
                        let mut indices = Vec::new();
                        match elem.items {
                            ElementItems::Functions(funcs) => {
                                for f in funcs {
                                    indices.push(f?);
                                }
                            }
                            ElementItems::Expressions(_, exprs) => {
                                for expr in exprs {
                                    let expr = expr?;
                                    indices.push(eval_funcref_const(&expr)?);
                                }
                            }
                        }
                        table_size = table_size.max(base + indices.len());
                        elem_segments.push((base, indices));
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let func_idx = bodies.len();
                let mut locals = Vec::new();
                let mut locals_reader = body.get_locals_reader()?;
                for _ in 0..locals_reader.get_count() {
                    let (count, ty) = locals_reader.read()?;
                    let _ = val_words(ty)?;
                    for _ in 0..count {
                        locals.push(ty);
                    }
                }
                let mut ops = Vec::new();
                let mut op_reader = body.get_operators_reader()?;
                while !op_reader.eof() {
                    let op = op_reader.read()?;
                    ops.push(lower_operator(&op, func_idx)?);
                }
                bodies.push(CodeBody { locals, ops });
            }
            Payload::DataSection(reader) => {
                for data in reader {
                    let data = data?;
                    if let wasmparser::DataKind::Active { offset_expr, .. } = data.kind {
                        let offset = eval_const_i32(&offset_expr, &globals)? as usize;
                        let end = offset.saturating_add(data.data.len());
                        ensure!(
                            end <= MAX_WASM_MEM_BYTES,
                            "Wasm data segment at 0x{offset:X}..0x{end:X} exceeds 512 KiB banked Cartridge RAM"
                        );
                        data_segments.push(DataInit {
                            offset,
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
        "Wasm function count ({}) disagrees with code bodies ({})",
        func_type_indices.len(),
        bodies.len()
    );

    let boot_idx = *exports
        .get("intv_boot")
        .context("Wasm module must export `intv_boot()`")?;
    let step_idx = *exports
        .get("intv_step")
        .context("Wasm module must export `intv_step(controllers: u32) -> u32`")?;
    let stic_ptr_idx = exports.get("intv_stic_ptr").copied();

    // Reachability pass (dead-function elimination across direct calls + indirect function table!)
    // so unused library helpers never bloat the 16-bit CP1610 ROM.
    let indirect_table = build_indirect_table(table_size, &elem_segments);
    let reachable =
        compute_reachable_functions(&bodies, &indirect_table, boot_idx, step_idx, stic_ptr_idx);

    let mut global_inits = Vec::new();
    for g in &globals {
        for (k, &w) in g.init_words.iter().enumerate() {
            global_inits.push((g.word_offset + (k as u16), w));
        }
    }

    // Build Fixed ROM Windows ($5000..=$6FFF, $7000..=$7FFF, $2000..=$2FFF, $4000..=$4FFF).
    let mut fixed_windows: Vec<(Assembler, usize)> = FIXED_ROM_WINDOWS
        .iter()
        .map(|&(base, cap)| (Assembler::new(base), cap))
        .collect();

    let boot_label = format!("wasm_fn_{boot_idx}");
    let step_label = format!("wasm_fn_{step_idx}");
    let stic_label = stic_ptr_idx.map(|i| format!("wasm_fn_{i}"));

    emit_kernel_and_runtime(
        &mut fixed_windows[0].0,
        title,
        year,
        initial_mem_pages,
        &global_inits,
        &boot_label,
        &step_label,
        stic_label.as_deref(),
    );

    // Emit 2-word `(page, addr)` indirect call table in Window 0.
    fixed_windows[0].0.label("_wasm_indirect_table_len");
    fixed_windows[0].0.emit_raw(indirect_table.len() as u16);
    fixed_windows[0].0.label("_wasm_indirect_table");
    for &entry in &indirect_table {
        match entry {
            Some(fn_idx) if reachable[fn_idx as usize] => {
                fixed_windows[0]
                    .0
                    .emit_label_addr(format!("wasm_fn_{fn_idx}_page"));
                fixed_windows[0]
                    .0
                    .emit_label_addr(format!("wasm_fn_{fn_idx}"));
            }
            _ => {
                fixed_windows[0].0.emit_raw(0x0000);
                fixed_windows[0].0.emit_raw(0x0000);
            }
        }
    }

    // Build compact non-zero banked RAM initialization spans (eliding unread embedded font PNG/BITS/JSON blobs).
    let uses_font_json = wasm_mentions_font_parser(wasm_bytes, &reachable);
    let data_spans = build_banked_data_spans(&data_segments, uses_font_json)?;

    // Place data spans across Fixed ROM windows (chaining via `0xFFFF, next_window_label` if needed).
    let mut win_cursor = 0usize;
    fixed_windows[win_cursor].0.label("_wasm_data_spans");
    let mut chain_id = 0usize;
    for (bank, dest_addr, words) in &data_spans {
        let needed = 3 + words.len() + 3;
        if fixed_windows[win_cursor].0.len_words() + needed > fixed_windows[win_cursor].1 {
            chain_id += 1;
            let next_lbl = format!("_wasm_data_chain_{chain_id}");
            fixed_windows[win_cursor].0.emit_raw(0xFFFF);
            fixed_windows[win_cursor].0.emit_label_addr(&next_lbl);
            win_cursor += 1;
            ensure!(
                win_cursor < fixed_windows.len(),
                "Wasm initialized data exceeds Intellivision Cartridge ROM capacity"
            );
            fixed_windows[win_cursor].0.label(&next_lbl);
        }
        fixed_windows[win_cursor].0.emit_raw(words.len() as u16);
        fixed_windows[win_cursor].0.emit_raw(*bank);
        fixed_windows[win_cursor].0.emit_raw(*dest_addr);
        for &w in words {
            fixed_windows[win_cursor].0.emit_raw(w);
        }
    }
    fixed_windows[win_cursor].0.emit_raw(0x0000);

    // Compile every reachable Wasm function into native CP1610 instructions, first-fit packed across up to
    // 16 x 24K-word (`$A000..=$FFFF`) page-flipped Cartridge ROM pages (`393,216` words capacity).
    let mut code_pages: Vec<Assembler> = vec![Assembler::new(PAGED_ROM_START)];
    let mut fn_locations: BTreeMap<usize, (u16, u16)> = BTreeMap::new();

    for (fn_idx, body) in bodies.iter().enumerate() {
        if !reachable[fn_idx] {
            continue;
        }
        let sig = &types[func_type_indices[fn_idx] as usize];
        let mut probe = Assembler::new(PAGED_ROM_START);
        compile_single_function(
            &mut probe,
            fn_idx,
            sig,
            body,
            &types,
            &func_type_indices,
            &globals,
        )?;
        let fn_words = probe.len_words();
        ensure!(
            fn_words <= PAGED_ROM_WORDS,
            "compiled CP1610 function #{fn_idx} ({fn_words} words) exceeds 24K-word $A000..=$FFFF ROM page"
        );

        let mut target_page = None;
        for (p_idx, page_asm) in code_pages.iter().enumerate() {
            if page_asm.len_words() + fn_words <= PAGED_ROM_WORDS {
                target_page = Some(p_idx);
                break;
            }
        }
        let page_idx = match target_page {
            Some(p) => p,
            None => {
                ensure!(
                    code_pages.len() < PAGED_ROM_PAGES,
                    "compiled CP1610 code overflows 16 x 24K-word Intellivision Cartridge ROM pages at function #{fn_idx}"
                );
                code_pages.push(Assembler::new(PAGED_ROM_START));
                code_pages.len() - 1
            }
        };
        let fn_addr = code_pages[page_idx].current_addr();
        compile_single_function(
            &mut code_pages[page_idx],
            fn_idx,
            sig,
            body,
            &types,
            &func_type_indices,
            &globals,
        )?;
        fn_locations.insert(fn_idx, (page_idx as u16, fn_addr));
    }

    // Collect all global symbol definitions across fixed ROM windows and paged `$A000..=$FFFF` code pages.
    let mut all_symbols: BTreeMap<String, u16> = BTreeMap::new();
    for (asm, _) in &fixed_windows {
        for name in [
            "_start",
            "_cart_title",
            "_vblank_isr",
            "_wasm_data_spans",
            "_wasm_indirect_table",
            "_wasm_indirect_table_len",
        ] {
            if let Some(addr) = asm.label_addr(name) {
                all_symbols.insert(name.to_string(), addr);
            }
        }
        for c in 1..=chain_id {
            let name = format!("_wasm_data_chain_{c}");
            if let Some(addr) = asm.label_addr(&name) {
                all_symbols.insert(name, addr);
            }
        }
        for rt in RUNTIME_SYMBOLS {
            if let Some(addr) = asm.label_addr(rt) {
                all_symbols.insert((*rt).to_string(), addr);
            }
        }
    }
    for (&fn_idx, &(page, addr)) in &fn_locations {
        all_symbols.insert(format!("wasm_fn_{fn_idx}"), addr);
        all_symbols.insert(format!("wasm_fn_{fn_idx}_page"), page);
    }

    let mut fixed_segments = Vec::new();
    for (mut asm, _) in fixed_windows {
        if asm.is_empty() {
            continue;
        }
        let base = asm.base_addr();
        for (sym, &addr) in &all_symbols {
            if asm.label_addr(sym).is_none() {
                asm.define_external(sym.clone(), addr);
            }
        }
        let words = asm.finish()?;
        fixed_segments.push(RomSegment {
            start_addr: base,
            words,
        });
    }

    let mut finished_pages = Vec::with_capacity(code_pages.len());
    for mut page_asm in code_pages {
        if page_asm.is_empty() {
            continue;
        }
        for (sym, &addr) in &all_symbols {
            if page_asm.label_addr(sym).is_none() {
                page_asm.define_external(sym.clone(), addr);
            }
        }
        finished_pages.push(page_asm.finish()?);
    }

    RomImage::from_paged_segments(fixed_segments, finished_pages, &[CART_RAM_RANGE])
}

const RUNTIME_SYMBOLS: &[&str] = &[
    "rt_copy_stic_from_vsp",
    "rt_far_call",
    "rt_enter_frame",
    "rt_leave_frame",
    "rt_unwind",
    "rt_i32_const_zero",
    "rt_i32_const_u16",
    "rt_i32_const",
    "rt_i64_const",
    "rt_lget32_0",
    "rt_lget32_1",
    "rt_lget32_2",
    "rt_lget32_3",
    "rt_lget32_4",
    "rt_lget32_5",
    "rt_lget32_6",
    "rt_lget32_7",
    "rt_lset32_0",
    "rt_lset32_1",
    "rt_lset32_2",
    "rt_lset32_3",
    "rt_lset32_4",
    "rt_lset32_5",
    "rt_lset32_6",
    "rt_lset32_7",
    "rt_ltee32_0",
    "rt_ltee32_1",
    "rt_ltee32_2",
    "rt_ltee32_3",
    "rt_ltee32_4",
    "rt_ltee32_5",
    "rt_ltee32_6",
    "rt_ltee32_7",
    "rt_local_get32",
    "rt_local_set32",
    "rt_local_tee32",
    "rt_local_get64",
    "rt_local_set64",
    "rt_local_tee64",
    "rt_global_get32",
    "rt_global_set32",
    "rt_global_get64",
    "rt_global_set64",
    "rt_pop_test32",
    "rt_select32",
    "rt_select64",
    "rt_call_indirect",
    "rt_i32_load_z",
    "rt_i32_load8_u_z",
    "rt_i32_load8_s_z",
    "rt_i32_load16_u_z",
    "rt_i32_load16_s_z",
    "rt_i32_load",
    "rt_i32_load8_u",
    "rt_i32_load8_s",
    "rt_i32_load16_u",
    "rt_i32_load16_s",
    "rt_i64_load",
    "rt_i64_load8_u",
    "rt_i64_load8_s",
    "rt_i64_load16_u",
    "rt_i64_load16_s",
    "rt_i64_load32_u",
    "rt_i64_load32_s",
    "rt_i32_store_z",
    "rt_i32_store8_z",
    "rt_i32_store16_z",
    "rt_i32_store",
    "rt_i32_store8",
    "rt_i32_store16",
    "rt_i64_store",
    "rt_i64_store8",
    "rt_i64_store16",
    "rt_i64_store32",
    "rt_memory_size",
    "rt_memory_grow",
    "rt_memory_fill",
    "rt_memory_copy",
    "rt_i32_add",
    "rt_i32_sub",
    "rt_i32_mul",
    "rt_i32_div_u",
    "rt_i32_div_s",
    "rt_i32_rem_u",
    "rt_i32_rem_s",
    "rt_i32_and",
    "rt_i32_or",
    "rt_i32_xor",
    "rt_i32_shl",
    "rt_i32_shr_u",
    "rt_i32_shr_s",
    "rt_i32_rotl",
    "rt_i32_rotr",
    "rt_i32_clz",
    "rt_i32_ctz",
    "rt_i32_popcnt",
    "rt_i32_extend8_s",
    "rt_i32_extend16_s",
    "rt_i32_eqz",
    "rt_i32_eq",
    "rt_i32_ne",
    "rt_i32_lt_u",
    "rt_i32_lt_s",
    "rt_i32_gt_u",
    "rt_i32_gt_s",
    "rt_i32_le_u",
    "rt_i32_le_s",
    "rt_i32_ge_u",
    "rt_i32_ge_s",
    "rt_i64_extend_i32_u",
    "rt_i64_extend_i32_s",
    "rt_i64_extend8_s",
    "rt_i64_extend16_s",
    "rt_i64_extend32_s",
    "rt_i64_add",
    "rt_i64_sub",
    "rt_i64_mul",
    "rt_i64_div_u",
    "rt_i64_div_s",
    "rt_i64_rem_u",
    "rt_i64_rem_s",
    "rt_i64_and",
    "rt_i64_or",
    "rt_i64_xor",
    "rt_i64_shl",
    "rt_i64_shr_u",
    "rt_i64_shr_s",
    "rt_i64_rotl",
    "rt_i64_rotr",
    "rt_i64_clz",
    "rt_i64_ctz",
    "rt_i64_popcnt",
    "rt_i64_eqz",
    "rt_i64_eq",
    "rt_i64_ne",
    "rt_i64_lt_u",
    "rt_i64_lt_s",
    "rt_i64_gt_u",
    "rt_i64_gt_s",
    "rt_i64_le_u",
    "rt_i64_le_s",
    "rt_i64_ge_u",
    "rt_i64_ge_s",
];

#[derive(Clone, Debug)]
enum FrameKind {
    Func,
    Block,
    Loop,
    If { has_else: bool, else_label: String },
}

#[derive(Clone, Debug)]
struct BlockFrame {
    kind: FrameKind,
    start_label: String,
    end_label: String,
    base_types: Vec<ValType>,
    base_words: usize,
    param_types: Vec<ValType>,
    param_words: usize,
    result_types: Vec<ValType>,
    result_words: usize,
    polymorphic: bool,
}

#[allow(clippy::too_many_lines)]
fn compile_single_function(
    asm: &mut Assembler,
    fn_idx: usize,
    sig: &FuncType,
    body: &CodeBody,
    types: &[FuncType],
    func_type_indices: &[u32],
    globals: &[GlobalSlot],
) -> Result<()> {
    let mut local_types: Vec<ValType> = Vec::with_capacity(sig.params().len() + body.locals.len());
    local_types.extend_from_slice(sig.params());
    local_types.extend_from_slice(&body.locals);

    let mut local_offsets: Vec<u16> = Vec::with_capacity(local_types.len());
    let mut cursor_words: u16 = 0;
    for &ty in &local_types {
        local_offsets.push(cursor_words);
        cursor_words += val_words(ty)? as u16;
    }
    let param_words: u16 = sig
        .params()
        .iter()
        .map(|&t| val_words(t))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .sum::<usize>() as u16;
    let result_types: Vec<ValType> = sig.results().to_vec();
    let result_words = types_words(&result_types)?;

    let fn_label = format!("wasm_fn_{fn_idx}");
    let fn_exit_label = format!("_fn_{fn_idx}_exit");
    asm.label(&fn_label);
    asm.pshr(Reg::R5);
    asm.jsr(Reg::R5, "rt_enter_frame");
    asm.emit_raw(param_words);
    asm.emit_raw(cursor_words);

    let mut val_stack: Vec<ValType> = Vec::new();
    let mut ctrl_stack: Vec<BlockFrame> = vec![BlockFrame {
        kind: FrameKind::Func,
        start_label: fn_label,
        end_label: fn_exit_label.clone(),
        base_types: Vec::new(),
        base_words: 0,
        param_types: Vec::new(),
        param_words: 0,
        result_types: result_types.clone(),
        result_words,
        polymorphic: false,
    }];
    let mut label_seq: u32 = 0;
    let mut next_lbl = |prefix: &str| -> String {
        label_seq += 1;
        format!("_f{fn_idx}_{prefix}_{label_seq}")
    };

    for op in &body.ops {
        let is_poly = ctrl_stack.last().is_none_or(|f| f.polymorphic);

        match op {
            SimpleOp::Block(bt) => {
                let (params, results) = block_sig(*bt, types)?;
                let p_words = types_words(&params)?;
                let r_words = types_words(&results)?;
                let base_types = if is_poly {
                    val_stack.clone()
                } else {
                    let keep = val_stack.len().saturating_sub(params.len());
                    val_stack[..keep].to_vec()
                };
                let base_words = types_words(&base_types)?;
                if !is_poly {
                    val_stack.clone_from(&base_types);
                    val_stack.extend_from_slice(&params);
                }
                let end_label = next_lbl("blk_end");
                ctrl_stack.push(BlockFrame {
                    kind: FrameKind::Block,
                    start_label: String::new(),
                    end_label,
                    base_types,
                    base_words,
                    param_types: params,
                    param_words: p_words,
                    result_types: results,
                    result_words: r_words,
                    polymorphic: is_poly,
                });
                continue;
            }
            SimpleOp::Loop(bt) => {
                let (params, results) = block_sig(*bt, types)?;
                let p_words = types_words(&params)?;
                let r_words = types_words(&results)?;
                let base_types = if is_poly {
                    val_stack.clone()
                } else {
                    let keep = val_stack.len().saturating_sub(params.len());
                    val_stack[..keep].to_vec()
                };
                let base_words = types_words(&base_types)?;
                if !is_poly {
                    val_stack.clone_from(&base_types);
                    val_stack.extend_from_slice(&params);
                }
                let start_label = next_lbl("lp_top");
                let end_label = next_lbl("lp_end");
                if !is_poly {
                    asm.label(&start_label);
                }
                ctrl_stack.push(BlockFrame {
                    kind: FrameKind::Loop,
                    start_label,
                    end_label,
                    base_types,
                    base_words,
                    param_types: params,
                    param_words: p_words,
                    result_types: results,
                    result_words: r_words,
                    polymorphic: is_poly,
                });
                continue;
            }
            SimpleOp::If(bt) => {
                if !is_poly {
                    let _ = val_stack.pop(); // cond: i32
                }
                let (params, results) = block_sig(*bt, types)?;
                let p_words = types_words(&params)?;
                let r_words = types_words(&results)?;
                let base_types = if is_poly {
                    val_stack.clone()
                } else {
                    let keep = val_stack.len().saturating_sub(params.len());
                    val_stack[..keep].to_vec()
                };
                let base_words = types_words(&base_types)?;
                let else_label = next_lbl("if_else");
                let end_label = next_lbl("if_end");
                if !is_poly {
                    asm.jsr(Reg::R5, "rt_pop_test32");
                    asm.branch(Cond::Beq, &else_label);
                    val_stack.clone_from(&base_types);
                    val_stack.extend_from_slice(&params);
                }
                ctrl_stack.push(BlockFrame {
                    kind: FrameKind::If {
                        has_else: false,
                        else_label,
                    },
                    start_label: String::new(),
                    end_label,
                    base_types,
                    base_words,
                    param_types: params,
                    param_words: p_words,
                    result_types: results,
                    result_words: r_words,
                    polymorphic: is_poly,
                });
                continue;
            }
            SimpleOp::Else => {
                let outer_poly = ctrl_stack
                    .len()
                    .checked_sub(2)
                    .is_some_and(|i| ctrl_stack[i].polymorphic);
                let top = ctrl_stack
                    .last_mut()
                    .context("Wasm `else` with empty control stack")?;
                let end_label = top.end_label.clone();
                if let FrameKind::If {
                    has_else,
                    else_label,
                } = &mut top.kind
                {
                    *has_else = true;
                    if !outer_poly {
                        if !top.polymorphic {
                            asm.branch(Cond::B, &end_label);
                        }
                        asm.label(else_label.clone());
                    }
                    val_stack.clone_from(&top.base_types);
                    val_stack.extend_from_slice(&top.param_types);
                    top.polymorphic = outer_poly;
                } else {
                    bail!("Wasm `else` outside `if` in function #{fn_idx}");
                }
                continue;
            }
            SimpleOp::End => {
                let Some(frame) = ctrl_stack.pop() else {
                    break;
                };
                let outer_poly = ctrl_stack.last().is_some_and(|f| f.polymorphic);
                if !outer_poly {
                    if let FrameKind::If {
                        has_else: false,
                        else_label,
                    } = &frame.kind
                    {
                        asm.label(else_label.clone());
                    }
                    asm.label(&frame.end_label);
                }
                val_stack = frame.base_types;
                val_stack.extend_from_slice(&frame.result_types);
                continue;
            }
            _ if is_poly => {
                continue;
            }
            _ => {}
        }

        // Reachable instructions:
        match op {
            SimpleOp::Unreachable => {
                asm.hlt();
                if let Some(top) = ctrl_stack.last_mut() {
                    top.polymorphic = true;
                }
            }
            SimpleOp::Nop => {}
            SimpleOp::Return => {
                let func_frame = &ctrl_stack[0];
                let cur_words = types_words(&val_stack)?;
                let keep = func_frame.result_words;
                let drop = cur_words.saturating_sub(keep);
                emit_unwind_if_needed(asm, drop, keep);
                asm.branch(Cond::B, &func_frame.end_label);
                if let Some(top) = ctrl_stack.last_mut() {
                    top.polymorphic = true;
                }
            }
            SimpleOp::Br(depth) => {
                let idx = ctrl_stack
                    .len()
                    .checked_sub(1 + (*depth as usize))
                    .context("invalid Wasm br depth")?;
                let (target, base_w, keep_w) = branch_target_info(&ctrl_stack[idx]);
                let cur_w = types_words(&val_stack)?;
                let drop_w = cur_w.saturating_sub(base_w + keep_w);
                emit_unwind_if_needed(asm, drop_w, keep_w);
                asm.branch(Cond::B, &target);
                if let Some(top) = ctrl_stack.last_mut() {
                    top.polymorphic = true;
                }
            }
            SimpleOp::BrIf(depth) => {
                let _ = val_stack.pop(); // cond: i32
                let idx = ctrl_stack
                    .len()
                    .checked_sub(1 + (*depth as usize))
                    .context("invalid Wasm br_if depth")?;
                let (target, base_w, keep_w) = branch_target_info(&ctrl_stack[idx]);
                let cur_w = types_words(&val_stack)?;
                let drop_w = cur_w.saturating_sub(base_w + keep_w);
                asm.jsr(Reg::R5, "rt_pop_test32");
                if drop_w == 0 {
                    asm.branch(Cond::Bneq, &target);
                } else {
                    let skip = next_lbl("brif_skip");
                    asm.branch(Cond::Beq, &skip);
                    emit_unwind_if_needed(asm, drop_w, keep_w);
                    asm.branch(Cond::B, &target);
                    asm.label(&skip);
                }
            }
            SimpleOp::BrTable { targets, default } => {
                let _ = val_stack.pop(); // selector: i32
                let cur_w = types_words(&val_stack)?;
                // Pop selector into (R0=lo, R1=hi)
                asm.subi(2, Reg::R4);
                asm.pshr(Reg::R4);
                asm.mvi_ind(Reg::R4, Reg::R0);
                asm.mvi_ind(Reg::R4, Reg::R1);
                asm.pulr(Reg::R4);

                let def_lbl = next_lbl("brt_def");
                asm.tstr(Reg::R1);
                asm.branch(Cond::Bneq, &def_lbl);

                let mut case_labels = Vec::with_capacity(targets.len());
                for (i, _) in targets.iter().enumerate() {
                    let cl = next_lbl("brt_case");
                    asm.cmpi(i as u16, Reg::R0);
                    asm.branch(Cond::Beq, &cl);
                    case_labels.push(cl);
                }
                asm.branch(Cond::B, &def_lbl);

                for (cl, &depth) in case_labels.iter().zip(targets) {
                    asm.label(cl);
                    let idx = ctrl_stack
                        .len()
                        .checked_sub(1 + (depth as usize))
                        .context("invalid br_table target depth")?;
                    let (target, base_w, keep_w) = branch_target_info(&ctrl_stack[idx]);
                    let drop_w = cur_w.saturating_sub(base_w + keep_w);
                    emit_unwind_if_needed(asm, drop_w, keep_w);
                    asm.branch(Cond::B, &target);
                }

                asm.label(&def_lbl);
                let idx = ctrl_stack
                    .len()
                    .checked_sub(1 + (*default as usize))
                    .context("invalid br_table default depth")?;
                let (target, base_w, keep_w) = branch_target_info(&ctrl_stack[idx]);
                let drop_w = cur_w.saturating_sub(base_w + keep_w);
                emit_unwind_if_needed(asm, drop_w, keep_w);
                asm.branch(Cond::B, &target);

                if let Some(top) = ctrl_stack.last_mut() {
                    top.polymorphic = true;
                }
            }
            SimpleOp::Call(callee) => {
                let callee_sig = &types[func_type_indices[*callee as usize] as usize];
                for _ in callee_sig.params() {
                    let _ = val_stack.pop();
                }
                val_stack.extend_from_slice(callee_sig.results());
                asm.jsr(Reg::R5, "rt_far_call");
                asm.emit_label_addr(format!("wasm_fn_{callee}_page"));
                asm.emit_label_addr(format!("wasm_fn_{callee}"));
            }
            SimpleOp::CallIndirect(type_idx) => {
                let _ = val_stack.pop(); // table_idx: i32
                let callee_sig = &types[*type_idx as usize];
                for _ in callee_sig.params() {
                    let _ = val_stack.pop();
                }
                val_stack.extend_from_slice(callee_sig.results());
                asm.jsr(Reg::R5, "rt_call_indirect");
            }
            SimpleOp::Drop => {
                let ty = val_stack.pop().unwrap_or(ValType::I32);
                asm.subi(val_words(ty)? as u16, Reg::R4);
            }
            SimpleOp::Select => {
                let _ = val_stack.pop(); // cond: i32
                let _ = val_stack.pop(); // val2: T
                let ty = *val_stack.last().unwrap_or(&ValType::I32);
                if ty == ValType::I64 {
                    asm.jsr(Reg::R5, "rt_select64");
                } else {
                    asm.jsr(Reg::R5, "rt_select32");
                }
            }
            SimpleOp::LocalGet(idx) => {
                let ty = local_types[*idx as usize];
                let off = local_offsets[*idx as usize];
                val_stack.push(ty);
                if ty == ValType::I32 && off < 16 && off.is_multiple_of(2) {
                    asm.jsr(Reg::R5, format!("rt_lget32_{}", off / 2));
                } else {
                    asm.jsr(
                        Reg::R5,
                        if ty == ValType::I64 {
                            "rt_local_get64"
                        } else {
                            "rt_local_get32"
                        },
                    );
                    asm.emit_raw(off);
                }
            }
            SimpleOp::LocalSet(idx) => {
                let ty = local_types[*idx as usize];
                let off = local_offsets[*idx as usize];
                let _ = val_stack.pop();
                if ty == ValType::I32 && off < 16 && off.is_multiple_of(2) {
                    asm.jsr(Reg::R5, format!("rt_lset32_{}", off / 2));
                } else {
                    asm.jsr(
                        Reg::R5,
                        if ty == ValType::I64 {
                            "rt_local_set64"
                        } else {
                            "rt_local_set32"
                        },
                    );
                    asm.emit_raw(off);
                }
            }
            SimpleOp::LocalTee(idx) => {
                let ty = local_types[*idx as usize];
                let off = local_offsets[*idx as usize];
                if ty == ValType::I32 && off < 16 && off.is_multiple_of(2) {
                    asm.jsr(Reg::R5, format!("rt_ltee32_{}", off / 2));
                } else {
                    asm.jsr(
                        Reg::R5,
                        if ty == ValType::I64 {
                            "rt_local_tee64"
                        } else {
                            "rt_local_tee32"
                        },
                    );
                    asm.emit_raw(off);
                }
            }
            SimpleOp::GlobalGet(idx) => {
                let g = &globals[*idx as usize];
                val_stack.push(g.ty);
                asm.jsr(
                    Reg::R5,
                    if g.ty == ValType::I64 {
                        "rt_global_get64"
                    } else {
                        "rt_global_get32"
                    },
                );
                asm.emit_raw(g.word_offset);
            }
            SimpleOp::GlobalSet(idx) => {
                let g = &globals[*idx as usize];
                let _ = val_stack.pop();
                asm.jsr(
                    Reg::R5,
                    if g.ty == ValType::I64 {
                        "rt_global_set64"
                    } else {
                        "rt_global_set32"
                    },
                );
                asm.emit_raw(g.word_offset);
            }
            SimpleOp::MemLoad {
                helper,
                offset,
                res,
            } => {
                let _ = val_stack.pop(); // addr: i32
                val_stack.push(*res);
                if *offset == 0
                    && let Some(z_helper) = zero_offset_helper(helper)
                {
                    asm.jsr(Reg::R5, z_helper);
                } else {
                    asm.jsr(Reg::R5, *helper);
                    asm.emit_raw((*offset & 0xFFFF) as u16);
                    asm.emit_raw((*offset >> 16) as u16);
                }
            }
            SimpleOp::MemStore { helper, offset } => {
                let _ = val_stack.pop(); // val
                let _ = val_stack.pop(); // addr: i32
                if *offset == 0
                    && let Some(z_helper) = zero_offset_helper(helper)
                {
                    asm.jsr(Reg::R5, z_helper);
                } else {
                    asm.jsr(Reg::R5, *helper);
                    asm.emit_raw((*offset & 0xFFFF) as u16);
                    asm.emit_raw((*offset >> 16) as u16);
                }
            }
            SimpleOp::MemorySize => {
                val_stack.push(ValType::I32);
                asm.jsr(Reg::R5, "rt_memory_size");
            }
            SimpleOp::MemoryGrow => {
                asm.jsr(Reg::R5, "rt_memory_grow");
            }
            SimpleOp::MemoryCopy => {
                let _ = val_stack.pop();
                let _ = val_stack.pop();
                let _ = val_stack.pop();
                asm.jsr(Reg::R5, "rt_memory_copy");
            }
            SimpleOp::MemoryFill => {
                let _ = val_stack.pop();
                let _ = val_stack.pop();
                let _ = val_stack.pop();
                asm.jsr(Reg::R5, "rt_memory_fill");
            }
            SimpleOp::I32Const(v) => {
                val_stack.push(ValType::I32);
                let u = *v as u32;
                if u == 0 {
                    asm.jsr(Reg::R5, "rt_i32_const_zero");
                } else if (u >> 16) == 0 {
                    asm.jsr(Reg::R5, "rt_i32_const_u16");
                    asm.emit_raw(u as u16);
                } else {
                    asm.jsr(Reg::R5, "rt_i32_const");
                    asm.emit_raw((u & 0xFFFF) as u16);
                    asm.emit_raw((u >> 16) as u16);
                }
            }
            SimpleOp::I64Const(v) => {
                val_stack.push(ValType::I64);
                let u = *v as u64;
                asm.jsr(Reg::R5, "rt_i64_const");
                asm.emit_raw((u & 0xFFFF) as u16);
                asm.emit_raw(((u >> 16) & 0xFFFF) as u16);
                asm.emit_raw(((u >> 32) & 0xFFFF) as u16);
                asm.emit_raw(((u >> 48) & 0xFFFF) as u16);
            }
            SimpleOp::Unary32(helper) => {
                asm.jsr(Reg::R5, *helper);
            }
            SimpleOp::Binary32(helper) => {
                let _ = val_stack.pop();
                asm.jsr(Reg::R5, *helper);
            }
            SimpleOp::Unary64To32(helper) => {
                let _ = val_stack.pop();
                val_stack.push(ValType::I32);
                asm.jsr(Reg::R5, *helper);
            }
            SimpleOp::Binary64To32(helper) => {
                let _ = val_stack.pop();
                let _ = val_stack.pop();
                val_stack.push(ValType::I32);
                asm.jsr(Reg::R5, *helper);
            }
            SimpleOp::Unary64(helper) => {
                asm.jsr(Reg::R5, *helper);
            }
            SimpleOp::Binary64(helper) => {
                let _ = val_stack.pop();
                asm.jsr(Reg::R5, *helper);
            }
            SimpleOp::I32WrapI64 => {
                let _ = val_stack.pop();
                val_stack.push(ValType::I32);
                asm.subi(2, Reg::R4);
            }
            SimpleOp::I64ExtendI32S => {
                let _ = val_stack.pop();
                val_stack.push(ValType::I64);
                asm.jsr(Reg::R5, "rt_i64_extend_i32_s");
            }
            SimpleOp::I64ExtendI32U => {
                let _ = val_stack.pop();
                val_stack.push(ValType::I64);
                asm.jsr(Reg::R5, "rt_i64_extend_i32_u");
            }
            SimpleOp::Block(_)
            | SimpleOp::Loop(_)
            | SimpleOp::If(_)
            | SimpleOp::Else
            | SimpleOp::End => {}
        }
    }

    // Ensure function exit label exists if `End` popped it already or fell off.
    if asm.label_addr(&fn_exit_label).is_none() {
        asm.label(&fn_exit_label);
    }
    asm.jsr(Reg::R5, "rt_leave_frame");
    asm.pulr(Reg::R7);
    Ok(())
}

fn zero_offset_helper(helper: &str) -> Option<&'static str> {
    Some(match helper {
        "rt_i32_load" => "rt_i32_load_z",
        "rt_i32_load8_u" => "rt_i32_load8_u_z",
        "rt_i32_load8_s" => "rt_i32_load8_s_z",
        "rt_i32_load16_u" => "rt_i32_load16_u_z",
        "rt_i32_load16_s" => "rt_i32_load16_s_z",
        "rt_i32_store" => "rt_i32_store_z",
        "rt_i32_store8" => "rt_i32_store8_z",
        "rt_i32_store16" => "rt_i32_store16_z",
        _ => return None,
    })
}

fn emit_unwind_if_needed(asm: &mut Assembler, drop_words: usize, keep_words: usize) {
    if drop_words == 0 {
        return;
    }
    if keep_words == 0 {
        asm.subi(drop_words as u16, Reg::R4);
    } else {
        asm.jsr(Reg::R5, "rt_unwind");
        asm.emit_raw(drop_words as u16);
        asm.emit_raw(keep_words as u16);
    }
}

fn branch_target_info(frame: &BlockFrame) -> (String, usize, usize) {
    match frame.kind {
        FrameKind::Loop => (
            frame.start_label.clone(),
            frame.base_words,
            frame.param_words,
        ),
        _ => (
            frame.end_label.clone(),
            frame.base_words,
            frame.result_words,
        ),
    }
}

fn block_sig(bt: BlockType, types: &[FuncType]) -> Result<(Vec<ValType>, Vec<ValType>)> {
    Ok(match bt {
        BlockType::Empty => (Vec::new(), Vec::new()),
        BlockType::Type(t) => {
            let _ = val_words(t)?;
            (Vec::new(), vec![t])
        }
        BlockType::FuncType(idx) => {
            let ft = types
                .get(idx as usize)
                .context("invalid block FuncType index")?;
            (ft.params().to_vec(), ft.results().to_vec())
        }
    })
}

fn val_words(ty: ValType) -> Result<usize> {
    match ty {
        ValType::I32 => Ok(2),
        ValType::I64 => Ok(4),
        other => bail!(
            "floating-point or reference Wasm value type {other:?} is not supported on float-free CP1610"
        ),
    }
}

fn types_words(tys: &[ValType]) -> Result<usize> {
    let mut sum = 0;
    for &t in tys {
        sum += val_words(t)?;
    }
    Ok(sum)
}

#[allow(clippy::too_many_lines)]
fn lower_operator(op: &Operator<'_>, func_idx: usize) -> Result<SimpleOp> {
    Ok(match op {
        Operator::Unreachable => SimpleOp::Unreachable,
        Operator::Nop => SimpleOp::Nop,
        Operator::Block { blockty } => SimpleOp::Block(*blockty),
        Operator::Loop { blockty } => SimpleOp::Loop(*blockty),
        Operator::If { blockty } => SimpleOp::If(*blockty),
        Operator::Else => SimpleOp::Else,
        Operator::End => SimpleOp::End,
        Operator::Br { relative_depth } => SimpleOp::Br(*relative_depth),
        Operator::BrIf { relative_depth } => SimpleOp::BrIf(*relative_depth),
        Operator::BrTable { targets } => {
            let mut list = Vec::new();
            for t in targets.targets() {
                list.push(t?);
            }
            SimpleOp::BrTable {
                targets: list,
                default: targets.default(),
            }
        }
        Operator::Return => SimpleOp::Return,
        Operator::Call { function_index } => SimpleOp::Call(*function_index),
        Operator::CallIndirect { type_index, .. } => SimpleOp::CallIndirect(*type_index),
        Operator::Drop => SimpleOp::Drop,
        Operator::Select => SimpleOp::Select,
        Operator::LocalGet { local_index } => SimpleOp::LocalGet(*local_index),
        Operator::LocalSet { local_index } => SimpleOp::LocalSet(*local_index),
        Operator::LocalTee { local_index } => SimpleOp::LocalTee(*local_index),
        Operator::GlobalGet { global_index } => SimpleOp::GlobalGet(*global_index),
        Operator::GlobalSet { global_index } => SimpleOp::GlobalSet(*global_index),

        Operator::I32Load { memarg } => SimpleOp::MemLoad {
            helper: "rt_i32_load",
            offset: memarg.offset as u32,
            res: ValType::I32,
        },
        Operator::I32Load8S { memarg } => SimpleOp::MemLoad {
            helper: "rt_i32_load8_s",
            offset: memarg.offset as u32,
            res: ValType::I32,
        },
        Operator::I32Load8U { memarg } => SimpleOp::MemLoad {
            helper: "rt_i32_load8_u",
            offset: memarg.offset as u32,
            res: ValType::I32,
        },
        Operator::I32Load16S { memarg } => SimpleOp::MemLoad {
            helper: "rt_i32_load16_s",
            offset: memarg.offset as u32,
            res: ValType::I32,
        },
        Operator::I32Load16U { memarg } => SimpleOp::MemLoad {
            helper: "rt_i32_load16_u",
            offset: memarg.offset as u32,
            res: ValType::I32,
        },
        Operator::I64Load { memarg } => SimpleOp::MemLoad {
            helper: "rt_i64_load",
            offset: memarg.offset as u32,
            res: ValType::I64,
        },
        Operator::I64Load8S { memarg } => SimpleOp::MemLoad {
            helper: "rt_i64_load8_s",
            offset: memarg.offset as u32,
            res: ValType::I64,
        },
        Operator::I64Load8U { memarg } => SimpleOp::MemLoad {
            helper: "rt_i64_load8_u",
            offset: memarg.offset as u32,
            res: ValType::I64,
        },
        Operator::I64Load16S { memarg } => SimpleOp::MemLoad {
            helper: "rt_i64_load16_s",
            offset: memarg.offset as u32,
            res: ValType::I64,
        },
        Operator::I64Load16U { memarg } => SimpleOp::MemLoad {
            helper: "rt_i64_load16_u",
            offset: memarg.offset as u32,
            res: ValType::I64,
        },
        Operator::I64Load32S { memarg } => SimpleOp::MemLoad {
            helper: "rt_i64_load32_s",
            offset: memarg.offset as u32,
            res: ValType::I64,
        },
        Operator::I64Load32U { memarg } => SimpleOp::MemLoad {
            helper: "rt_i64_load32_u",
            offset: memarg.offset as u32,
            res: ValType::I64,
        },

        Operator::I32Store { memarg } => SimpleOp::MemStore {
            helper: "rt_i32_store",
            offset: memarg.offset as u32,
        },
        Operator::I32Store8 { memarg } => SimpleOp::MemStore {
            helper: "rt_i32_store8",
            offset: memarg.offset as u32,
        },
        Operator::I32Store16 { memarg } => SimpleOp::MemStore {
            helper: "rt_i32_store16",
            offset: memarg.offset as u32,
        },
        Operator::I64Store { memarg } => SimpleOp::MemStore {
            helper: "rt_i64_store",
            offset: memarg.offset as u32,
        },
        Operator::I64Store8 { memarg } => SimpleOp::MemStore {
            helper: "rt_i64_store8",
            offset: memarg.offset as u32,
        },
        Operator::I64Store16 { memarg } => SimpleOp::MemStore {
            helper: "rt_i64_store16",
            offset: memarg.offset as u32,
        },
        Operator::I64Store32 { memarg } => SimpleOp::MemStore {
            helper: "rt_i64_store32",
            offset: memarg.offset as u32,
        },

        Operator::MemorySize { .. } => SimpleOp::MemorySize,
        Operator::MemoryGrow { .. } => SimpleOp::MemoryGrow,
        Operator::MemoryCopy { .. } => SimpleOp::MemoryCopy,
        Operator::MemoryFill { .. } => SimpleOp::MemoryFill,

        Operator::I32Const { value } => SimpleOp::I32Const(*value),
        Operator::I64Const { value } => SimpleOp::I64Const(*value),

        Operator::I32Eqz => SimpleOp::Unary32("rt_i32_eqz"),
        Operator::I32Eq => SimpleOp::Binary32("rt_i32_eq"),
        Operator::I32Ne => SimpleOp::Binary32("rt_i32_ne"),
        Operator::I32LtS => SimpleOp::Binary32("rt_i32_lt_s"),
        Operator::I32LtU => SimpleOp::Binary32("rt_i32_lt_u"),
        Operator::I32GtS => SimpleOp::Binary32("rt_i32_gt_s"),
        Operator::I32GtU => SimpleOp::Binary32("rt_i32_gt_u"),
        Operator::I32LeS => SimpleOp::Binary32("rt_i32_le_s"),
        Operator::I32LeU => SimpleOp::Binary32("rt_i32_le_u"),
        Operator::I32GeS => SimpleOp::Binary32("rt_i32_ge_s"),
        Operator::I32GeU => SimpleOp::Binary32("rt_i32_ge_u"),

        Operator::I32Clz => SimpleOp::Unary32("rt_i32_clz"),
        Operator::I32Ctz => SimpleOp::Unary32("rt_i32_ctz"),
        Operator::I32Popcnt => SimpleOp::Unary32("rt_i32_popcnt"),
        Operator::I32Add => SimpleOp::Binary32("rt_i32_add"),
        Operator::I32Sub => SimpleOp::Binary32("rt_i32_sub"),
        Operator::I32Mul => SimpleOp::Binary32("rt_i32_mul"),
        Operator::I32DivS => SimpleOp::Binary32("rt_i32_div_s"),
        Operator::I32DivU => SimpleOp::Binary32("rt_i32_div_u"),
        Operator::I32RemS => SimpleOp::Binary32("rt_i32_rem_s"),
        Operator::I32RemU => SimpleOp::Binary32("rt_i32_rem_u"),
        Operator::I32And => SimpleOp::Binary32("rt_i32_and"),
        Operator::I32Or => SimpleOp::Binary32("rt_i32_or"),
        Operator::I32Xor => SimpleOp::Binary32("rt_i32_xor"),
        Operator::I32Shl => SimpleOp::Binary32("rt_i32_shl"),
        Operator::I32ShrS => SimpleOp::Binary32("rt_i32_shr_s"),
        Operator::I32ShrU => SimpleOp::Binary32("rt_i32_shr_u"),
        Operator::I32Rotl => SimpleOp::Binary32("rt_i32_rotl"),
        Operator::I32Rotr => SimpleOp::Binary32("rt_i32_rotr"),
        Operator::I32Extend8S => SimpleOp::Unary32("rt_i32_extend8_s"),
        Operator::I32Extend16S => SimpleOp::Unary32("rt_i32_extend16_s"),

        Operator::I64Eqz => SimpleOp::Unary64To32("rt_i64_eqz"),
        Operator::I64Eq => SimpleOp::Binary64To32("rt_i64_eq"),
        Operator::I64Ne => SimpleOp::Binary64To32("rt_i64_ne"),
        Operator::I64LtS => SimpleOp::Binary64To32("rt_i64_lt_s"),
        Operator::I64LtU => SimpleOp::Binary64To32("rt_i64_lt_u"),
        Operator::I64GtS => SimpleOp::Binary64To32("rt_i64_gt_s"),
        Operator::I64GtU => SimpleOp::Binary64To32("rt_i64_gt_u"),
        Operator::I64LeS => SimpleOp::Binary64To32("rt_i64_le_s"),
        Operator::I64LeU => SimpleOp::Binary64To32("rt_i64_le_u"),
        Operator::I64GeS => SimpleOp::Binary64To32("rt_i64_ge_s"),
        Operator::I64GeU => SimpleOp::Binary64To32("rt_i64_ge_u"),

        Operator::I64Clz => SimpleOp::Unary64("rt_i64_clz"),
        Operator::I64Ctz => SimpleOp::Unary64("rt_i64_ctz"),
        Operator::I64Popcnt => SimpleOp::Unary64("rt_i64_popcnt"),
        Operator::I64Add => SimpleOp::Binary64("rt_i64_add"),
        Operator::I64Sub => SimpleOp::Binary64("rt_i64_sub"),
        Operator::I64Mul => SimpleOp::Binary64("rt_i64_mul"),
        Operator::I64DivS => SimpleOp::Binary64("rt_i64_div_s"),
        Operator::I64DivU => SimpleOp::Binary64("rt_i64_div_u"),
        Operator::I64RemS => SimpleOp::Binary64("rt_i64_rem_s"),
        Operator::I64RemU => SimpleOp::Binary64("rt_i64_rem_u"),
        Operator::I64And => SimpleOp::Binary64("rt_i64_and"),
        Operator::I64Or => SimpleOp::Binary64("rt_i64_or"),
        Operator::I64Xor => SimpleOp::Binary64("rt_i64_xor"),
        Operator::I64Shl => SimpleOp::Binary64("rt_i64_shl"),
        Operator::I64ShrS => SimpleOp::Binary64("rt_i64_shr_s"),
        Operator::I64ShrU => SimpleOp::Binary64("rt_i64_shr_u"),
        Operator::I64Rotl => SimpleOp::Binary64("rt_i64_rotl"),
        Operator::I64Rotr => SimpleOp::Binary64("rt_i64_rotr"),
        Operator::I64Extend8S => SimpleOp::Unary64("rt_i64_extend8_s"),
        Operator::I64Extend16S => SimpleOp::Unary64("rt_i64_extend16_s"),
        Operator::I64Extend32S => SimpleOp::Unary64("rt_i64_extend32_s"),

        Operator::I32WrapI64 => SimpleOp::I32WrapI64,
        Operator::I64ExtendI32S => SimpleOp::I64ExtendI32S,
        Operator::I64ExtendI32U => SimpleOp::I64ExtendI32U,

        other => bail!("unsupported Wasm operator in function #{func_idx}: {other:?}"),
    })
}

fn eval_const_i32(expr: &ConstExpr<'_>, globals: &[GlobalSlot]) -> Result<i32> {
    let mut r = expr.get_operators_reader();
    let val = match r.read()? {
        Operator::I32Const { value } => value,
        Operator::GlobalGet { global_index } => {
            let g = globals
                .get(global_index as usize)
                .context("const expr global.get out of bounds")?;
            let lo = u32::from(g.init_words.first().copied().unwrap_or(0));
            let hi = u32::from(g.init_words.get(1).copied().unwrap_or(0));
            (lo | (hi << 16)) as i32
        }
        other => bail!("unsupported Wasm i32 const expression operator: {other:?}"),
    };
    Ok(val)
}

fn eval_const_words(
    ty: &GlobalType,
    expr: &ConstExpr<'_>,
    globals: &[GlobalSlot],
) -> Result<Vec<u16>> {
    let mut r = expr.get_operators_reader();
    match (ty.content_type, r.read()?) {
        (ValType::I32, Operator::I32Const { value }) => {
            let u = value as u32;
            Ok(vec![(u & 0xFFFF) as u16, (u >> 16) as u16])
        }
        (ValType::I64, Operator::I64Const { value }) => {
            let u = value as u64;
            Ok(vec![
                (u & 0xFFFF) as u16,
                ((u >> 16) & 0xFFFF) as u16,
                ((u >> 32) & 0xFFFF) as u16,
                ((u >> 48) & 0xFFFF) as u16,
            ])
        }
        (_, Operator::GlobalGet { global_index }) => Ok(globals
            .get(global_index as usize)
            .context("global initializer references unknown global")?
            .init_words
            .clone()),
        (vt, op) => bail!("unsupported global initializer ({vt:?}, {op:?})"),
    }
}

fn eval_funcref_const(expr: &ConstExpr<'_>) -> Result<u32> {
    let mut r = expr.get_operators_reader();
    match r.read()? {
        Operator::RefFunc { function_index } => Ok(function_index),
        Operator::RefNull { .. } => Ok(u32::MAX),
        other => bail!("unsupported element expression: {other:?}"),
    }
}

fn build_indirect_table(table_size: usize, elems: &[(usize, Vec<u32>)]) -> Vec<Option<u32>> {
    let mut tbl = vec![None; table_size];
    for (base, list) in elems {
        for (i, &fn_idx) in list.iter().enumerate() {
            if base + i >= tbl.len() {
                tbl.resize(base + i + 1, None);
            }
            tbl[base + i] = (fn_idx != u32::MAX).then_some(fn_idx);
        }
    }
    tbl
}

fn compute_reachable_functions(
    bodies: &[CodeBody],
    indirect_table: &[Option<u32>],
    boot_idx: u32,
    step_idx: u32,
    stic_ptr_idx: Option<u32>,
) -> Vec<bool> {
    let mut reachable = vec![false; bodies.len()];
    let mut queue = vec![boot_idx, step_idx];
    if let Some(s) = stic_ptr_idx {
        queue.push(s);
    }
    let mut uses_indirect = false;

    while let Some(idx) = queue.pop() {
        let i = idx as usize;
        if i >= bodies.len() || reachable[i] {
            continue;
        }
        reachable[i] = true;
        for op in &bodies[i].ops {
            match op {
                SimpleOp::Call(callee)
                    if !reachable.get(*callee as usize).copied().unwrap_or(true) =>
                {
                    queue.push(*callee);
                }
                SimpleOp::CallIndirect(_) if !uses_indirect => {
                    uses_indirect = true;
                    for &fn_idx in indirect_table.iter().flatten() {
                        queue.push(fn_idx);
                    }
                }
                _ => {}
            }
        }
    }
    reachable
}

fn wasm_mentions_font_parser(wasm_bytes: &[u8], reachable: &[bool]) -> bool {
    // `Font::from_json` emits `"font metrics are not valid"` in `.rodata`; if unreachable, `default.json` is unread.
    let needle = b"font metrics are not valid";
    let has_err_str = wasm_bytes.windows(needle.len()).any(|w| w == needle);
    let has_reachable = reachable.iter().any(|&r| r);
    has_err_str && has_reachable
}

fn build_banked_data_spans(
    segments: &[DataInit],
    keep_font_json: bool,
) -> Result<Vec<(u16, u16, Vec<u16>)>> {
    let mut max_end = 0usize;
    for seg in segments {
        max_end = max_end.max(seg.offset + seg.bytes.len());
    }
    if max_end == 0 {
        return Ok(Vec::new());
    }
    ensure!(
        max_end <= MAX_WASM_MEM_BYTES,
        "Wasm linear memory data ({max_end} bytes) exceeds 512 KiB banked Cartridge RAM"
    );
    let padded_len = (max_end + 1) & !1;
    let mut mem = vec![0u8; padded_len];
    for seg in segments {
        mem[seg.offset..seg.offset + seg.bytes.len()].copy_from_slice(&seg.bytes);
    }

    // Elide unreachable host-renderer font assets (`DEFAULT_FONT_ATLAS` PNG and `DEFAULT_FONT_BITS` 1-bit atlas,
    // plus `DEFAULT_FONT_JSON` when `Font::from_json` is unused), since STIC renders GROM/GRAM cards directly.
    elide_exact_blob(&mut mem, intellivision::game::text::DEFAULT_FONT_ATLAS);
    elide_exact_blob(&mut mem, intellivision::game::text::DEFAULT_FONT_BITS);
    elide_embedded_pngs(&mut mem);
    if !keep_font_json {
        elide_exact_blob(
            &mut mem,
            intellivision::game::text::DEFAULT_FONT_JSON.as_bytes(),
        );
    }

    // Group into 4,096-word (8,192-byte) Cartridge RAM banks and extract non-zero word runs.
    let total_words = mem.len() / 2;
    let mut spans: Vec<(u16, u16, Vec<u16>)> = Vec::new();
    let total_banks = total_words.div_ceil(0x1000);

    for bank in 0..total_banks {
        let bank_word_start = bank * 0x1000;
        let bank_word_end = (bank_word_start + 0x1000).min(total_words);
        let mut i = bank_word_start;
        while i < bank_word_end {
            let w = u16::from_le_bytes([mem[i * 2], mem[i * 2 + 1]]);
            if w == 0 {
                i += 1;
                continue;
            }
            let run_start = i;
            let mut run = vec![w];
            i += 1;
            while i < bank_word_end {
                let next_w = u16::from_le_bytes([mem[i * 2], mem[i * 2 + 1]]);
                if next_w != 0 {
                    run.push(next_w);
                    i += 1;
                    continue;
                }
                // Peek ahead: if fewer than 3 consecutive zero words before next non-zero word, merge across them!
                let mut z = 1usize;
                while i + z < bank_word_end && z < 4 {
                    let pw = u16::from_le_bytes([mem[(i + z) * 2], mem[(i + z) * 2 + 1]]);
                    if pw != 0 {
                        break;
                    }
                    z += 1;
                }
                if z <= 3 && i + z < bank_word_end {
                    run.extend(core::iter::repeat_n(0u16, z));
                    i += z;
                } else {
                    break;
                }
            }
            let addr_in_window = BANKED_RAM_START + ((run_start - bank_word_start) as u16);
            spans.push((bank as u16, addr_in_window, run));
        }
    }
    Ok(spans)
}

fn elide_embedded_pngs(mem: &mut [u8]) {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    const PNG_END: &[u8; 12] = b"\x00\x00\x00\x00IEND\xae\x42\x60\x82";
    let mut i = 0usize;
    while i + 20 <= mem.len() {
        if &mem[i..i + 8] == PNG_SIG
            && let Some(rel_end) = mem[i + 8..]
                .windows(PNG_END.len())
                .position(|w| w == PNG_END)
        {
            let end = i + 8 + rel_end + PNG_END.len();
            mem[i..end].fill(0);
            i = end;
            continue;
        }
        i += 1;
    }
}

fn elide_exact_blob(mem: &mut [u8], blob: &[u8]) {
    if blob.len() < 64 || mem.len() < blob.len() {
        return;
    }
    let head = &blob[..32];
    let mut pos = 0usize;
    while pos + blob.len() <= mem.len() {
        if let Some(rel) = mem[pos..pos + (mem.len() - pos - blob.len()) + 32]
            .windows(32)
            .position(|w| w == head)
        {
            let idx = pos + rel;
            if idx + blob.len() <= mem.len() && &mem[idx..idx + blob.len()] == blob {
                mem[idx..idx + blob.len()].fill(0);
                pos = idx + blob.len();
                continue;
            }
            pos = idx + 1;
        } else {
            break;
        }
    }
}
