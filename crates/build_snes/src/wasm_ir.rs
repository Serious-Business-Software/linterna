//! WebAssembly module parser producing a validated IR for WDC 65C816 AOT compilation.

use anyhow::{Result, bail, ensure};
use std::collections::BTreeMap;
use wasmparser::{
    BlockType, CompositeInnerType, ConstExpr, DataKind, ElementItems, ElementKind, Encoding,
    ExternalKind, Operator, Parser, Payload, TypeRef, ValType,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValWidth {
    B32,
    B64,
}

impl ValWidth {
    pub fn of(ty: ValType) -> Result<ValWidth> {
        match ty {
            ValType::I32 | ValType::F32 => Ok(ValWidth::B32),
            ValType::I64 | ValType::F64 => Ok(ValWidth::B64),
            other => bail!("unsupported WebAssembly value type {other:?} on 65C816"),
        }
    }

    pub const fn byte_len(self) -> u16 {
        match self {
            ValWidth::B32 => 4,
            ValWidth::B64 => 8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuncSig {
    pub params: Vec<ValWidth>,
    pub results: Vec<ValWidth>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockSig {
    pub params: u32,
    pub results: u32,
}

#[derive(Clone, Debug)]
pub struct GlobalIr {
    pub width: ValWidth,
    pub mutable: bool,
    pub init: u64,
}

#[derive(Clone, Debug)]
pub struct DataSeg {
    pub offset: u32,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct FuncIr {
    pub sig_idx: u32,
    pub extra_locals: Vec<ValWidth>,
    pub ops: Vec<IrOp>,
}

#[derive(Clone, Debug)]
pub enum IrOp {
    Unreachable,
    Nop,
    Block(BlockSig),
    Loop(BlockSig),
    If(BlockSig),
    Else,
    End,
    Br(u32),
    BrIf(u32),
    BrTable { targets: Vec<u32>, default: u32 },
    Return,
    Call(u32),
    CallIndirect { sig_idx: u32 },
    Drop,
    Select,
    LocalGet(u32),
    LocalSet(u32),
    LocalTee(u32),
    GlobalGet(u32),
    GlobalSet(u32),

    // Linear memory loads & stores (offset is folded with 0x7E2000 at compile time)
    I32Load(u32),
    I64Load(u32),
    I32Load8S(u32),
    I32Load8U(u32),
    I32Load16S(u32),
    I32Load16U(u32),
    I64Load8S(u32),
    I64Load8U(u32),
    I64Load16S(u32),
    I64Load16U(u32),
    I64Load32S(u32),
    I64Load32U(u32),
    I32Store(u32),
    I64Store(u32),
    I32Store8(u32),
    I32Store16(u32),
    I64Store8(u32),
    I64Store16(u32),
    I64Store32(u32),
    MemorySize,
    MemoryGrow,
    MemoryCopy,
    MemoryFill,

    // Constants
    I32Const(i32),
    I64Const(i64),

    // i32 comparisons
    I32Eqz,
    I32Eq,
    I32Ne,
    I32LtS,
    I32LtU,
    I32GtS,
    I32GtU,
    I32LeS,
    I32LeU,
    I32GeS,
    I32GeU,

    // i64 comparisons
    I64Eqz,
    I64Eq,
    I64Ne,
    I64LtS,
    I64LtU,
    I64GtS,
    I64GtU,
    I64LeS,
    I64LeU,
    I64GeS,
    I64GeU,

    // i32 ALU
    I32Clz,
    I32Ctz,
    I32Popcnt,
    I32Add,
    I32Sub,
    I32Mul,
    I32DivS,
    I32DivU,
    I32RemS,
    I32RemU,
    I32And,
    I32Or,
    I32Xor,
    I32Shl,
    I32ShrS,
    I32ShrU,
    I32Rotl,
    I32Rotr,

    // i64 ALU
    I64Clz,
    I64Ctz,
    I64Popcnt,
    I64Add,
    I64Sub,
    I64Mul,
    I64DivS,
    I64DivU,
    I64RemS,
    I64RemU,
    I64And,
    I64Or,
    I64Xor,
    I64Shl,
    I64ShrS,
    I64ShrU,
    I64Rotl,
    I64Rotr,

    // Conversions & sign-extensions
    I32WrapI64,
    I64ExtendI32S,
    I64ExtendI32U,
    I32Extend8S,
    I32Extend16S,
    I64Extend8S,
    I64Extend16S,
    I64Extend32S,

    // Bit-level float ops that may appear in dead serde_json enum branches
    F32Neg,
    F32Abs,
    F64Neg,
    F64Abs,
    DeadFloatUnary,
    DeadFloatBinaryToFloat,
    DeadFloatBinaryToI32,
}

#[derive(Clone, Debug)]
pub struct WasmModule {
    pub sigs: Vec<FuncSig>,
    pub funcs: Vec<FuncIr>,
    pub globals: Vec<GlobalIr>,
    pub table: Vec<Option<u32>>,
    pub data: Vec<DataSeg>,
    pub exports: BTreeMap<String, u32>,
    pub start_func: Option<u32>,
    pub initial_pages: u32,
}

impl WasmModule {
    pub fn parse(bytes: &[u8]) -> Result<WasmModule> {
        let mut sigs = Vec::new();
        let mut func_sig_indices = Vec::new();
        let mut globals: Vec<GlobalIr> = Vec::new();
        let mut table: Vec<Option<u32>> = Vec::new();
        let mut data = Vec::new();
        let mut exports = BTreeMap::new();
        let mut start_func = None;
        let mut initial_pages = 1u32;
        let mut bodies = Vec::new();

        for payload in Parser::new(0).parse_all(bytes) {
            let payload = payload?;
            match payload {
                Payload::Version { num, encoding, .. } => {
                    ensure!(
                        encoding == Encoding::Module && num == 1,
                        "expected WebAssembly version 1 module"
                    );
                }
                Payload::TypeSection(reader) => {
                    for rec_group in reader {
                        let rec_group = rec_group?;
                        for sub in rec_group.into_types() {
                            let CompositeInnerType::Func(ft) = sub.composite_type.inner else {
                                bail!("unsupported non-function composite type in Wasm module");
                            };
                            let params = ft
                                .params()
                                .iter()
                                .copied()
                                .map(ValWidth::of)
                                .collect::<Result<Vec<_>>>()?;
                            let results = ft
                                .results()
                                .iter()
                                .copied()
                                .map(ValWidth::of)
                                .collect::<Result<Vec<_>>>()?;
                            ensure!(
                                results.len() <= 1,
                                "multi-value returns ({}) are not supported",
                                results.len()
                            );
                            sigs.push(FuncSig { params, results });
                        }
                    }
                }
                Payload::ImportSection(reader) => {
                    for import in reader {
                        let import = import?;
                        if let TypeRef::Func(_) = import.ty {
                            bail!(
                                "Wasm module imports host function `{}.{}`; SNES builds must be self-contained `#![no_std]`",
                                import.module,
                                import.name
                            );
                        }
                    }
                }
                Payload::FunctionSection(reader) => {
                    for sig_idx in reader {
                        func_sig_indices.push(sig_idx?);
                    }
                }
                Payload::TableSection(reader) => {
                    for tbl in reader {
                        let tbl = tbl?;
                        let len = usize::try_from(tbl.ty.initial).unwrap_or(0);
                        if len > table.len() {
                            table.resize(len, None);
                        }
                    }
                }
                Payload::MemorySection(reader) => {
                    for mem in reader {
                        let mem = mem?;
                        initial_pages = u32::try_from(mem.initial).unwrap_or(2);
                    }
                }
                Payload::GlobalSection(reader) => {
                    for g in reader {
                        let g = g?;
                        let width = ValWidth::of(g.ty.content_type)?;
                        let init = eval_const_expr(&g.init_expr, &globals)?;
                        globals.push(GlobalIr {
                            width,
                            mutable: g.ty.mutable,
                            init,
                        });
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
                                        if base + i >= table.len() {
                                            table.resize(base + i + 1, None);
                                        }
                                        table[base + i] = Some(idx);
                                    }
                                }
                                ElementItems::Expressions(_, exprs) => {
                                    for (i, expr) in exprs.into_iter().enumerate() {
                                        let expr = expr?;
                                        let fn_idx = eval_ref_func(&expr)?;
                                        if base + i >= table.len() {
                                            table.resize(base + i + 1, None);
                                        }
                                        table[base + i] = fn_idx;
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
                    for seg in reader {
                        let seg = seg?;
                        if let DataKind::Active { offset_expr, .. } = seg.kind {
                            let offset = eval_const_expr(&offset_expr, &globals)? as u32;
                            if !seg.data.is_empty() {
                                data.push(DataSeg {
                                    offset,
                                    bytes: seg.data.to_vec(),
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        ensure!(
            bodies.len() == func_sig_indices.len(),
            "Wasm function section count ({}) mismatches code section count ({})",
            func_sig_indices.len(),
            bodies.len()
        );

        let mut funcs = Vec::with_capacity(bodies.len());
        for (fn_i, body) in bodies.into_iter().enumerate() {
            let sig_idx = func_sig_indices[fn_i];
            let mut extra_locals = Vec::new();
            let mut locals_reader = body.get_locals_reader()?;
            for _ in 0..locals_reader.get_count() {
                let (count, ty) = locals_reader.read()?;
                let w = ValWidth::of(ty)?;
                for _ in 0..count {
                    extra_locals.push(w);
                }
            }
            let mut ops = Vec::new();
            let mut ops_reader = body.get_operators_reader()?;
            while !ops_reader.eof() {
                let op = ops_reader.read()?;
                ops.push(lower_operator(op, &sigs)?);
            }
            funcs.push(FuncIr {
                sig_idx,
                extra_locals,
                ops,
            });
        }

        Ok(WasmModule {
            sigs,
            funcs,
            globals,
            table,
            data,
            exports,
            start_func,
            initial_pages,
        })
    }
}

fn block_sig(bt: BlockType, sigs: &[FuncSig]) -> Result<BlockSig> {
    Ok(match bt {
        BlockType::Empty => BlockSig {
            params: 0,
            results: 0,
        },
        BlockType::Type(_) => BlockSig {
            params: 0,
            results: 1,
        },
        BlockType::FuncType(idx) => {
            let s = sigs
                .get(idx as usize)
                .ok_or_else(|| anyhow::anyhow!("invalid block type index {idx}"))?;
            BlockSig {
                params: s.params.len() as u32,
                results: s.results.len() as u32,
            }
        }
    })
}

fn eval_const_expr(expr: &ConstExpr<'_>, globals: &[GlobalIr]) -> Result<u64> {
    let mut reader = expr.get_operators_reader();
    let mut val = 0u64;
    while !reader.eof() {
        match reader.read()? {
            Operator::I32Const { value } => val = (value as u32) as u64,
            Operator::I64Const { value } => val = value as u64,
            Operator::F32Const { value } => val = u64::from(value.bits()),
            Operator::F64Const { value } => val = value.bits(),
            Operator::GlobalGet { global_index } => {
                let g = globals.get(global_index as usize).ok_or_else(|| {
                    anyhow::anyhow!("const expr references unknown global {global_index}")
                })?;
                val = g.init;
            }
            Operator::End => break,
            other => bail!("unsupported Wasm const expression operator: {other:?}"),
        }
    }
    Ok(val)
}

fn eval_ref_func(expr: &ConstExpr<'_>) -> Result<Option<u32>> {
    let mut reader = expr.get_operators_reader();
    let mut out = None;
    while !reader.eof() {
        match reader.read()? {
            Operator::RefFunc { function_index } => out = Some(function_index),
            Operator::RefNull { .. } => out = None,
            Operator::End => break,
            other => bail!("unsupported element expression operator: {other:?}"),
        }
    }
    Ok(out)
}

fn off32(off: u64) -> Result<u32> {
    u32::try_from(off)
        .map_err(|_| anyhow::anyhow!("64-bit memory offset {off} exceeds 32-bit SNES bus"))
}

fn lower_operator(op: Operator<'_>, sigs: &[FuncSig]) -> Result<IrOp> {
    Ok(match op {
        Operator::Unreachable => IrOp::Unreachable,
        Operator::Nop => IrOp::Nop,
        Operator::Block { blockty } => IrOp::Block(block_sig(blockty, sigs)?),
        Operator::Loop { blockty } => IrOp::Loop(block_sig(blockty, sigs)?),
        Operator::If { blockty } => IrOp::If(block_sig(blockty, sigs)?),
        Operator::Else => IrOp::Else,
        Operator::End => IrOp::End,
        Operator::Br { relative_depth } => IrOp::Br(relative_depth),
        Operator::BrIf { relative_depth } => IrOp::BrIf(relative_depth),
        Operator::BrTable { targets } => {
            let mut list = Vec::with_capacity(targets.len() as usize);
            for item in targets.targets() {
                list.push(item?);
            }
            IrOp::BrTable {
                targets: list,
                default: targets.default(),
            }
        }
        Operator::Return => IrOp::Return,
        Operator::Call { function_index } => IrOp::Call(function_index),
        Operator::CallIndirect { type_index, .. } => IrOp::CallIndirect {
            sig_idx: type_index,
        },
        Operator::Drop => IrOp::Drop,
        Operator::Select | Operator::TypedSelect { .. } => IrOp::Select,
        Operator::LocalGet { local_index } => IrOp::LocalGet(local_index),
        Operator::LocalSet { local_index } => IrOp::LocalSet(local_index),
        Operator::LocalTee { local_index } => IrOp::LocalTee(local_index),
        Operator::GlobalGet { global_index } => IrOp::GlobalGet(global_index),
        Operator::GlobalSet { global_index } => IrOp::GlobalSet(global_index),

        Operator::I32Load { memarg } | Operator::F32Load { memarg } => {
            IrOp::I32Load(off32(memarg.offset)?)
        }
        Operator::I64Load { memarg } | Operator::F64Load { memarg } => {
            IrOp::I64Load(off32(memarg.offset)?)
        }
        Operator::I32Load8S { memarg } => IrOp::I32Load8S(off32(memarg.offset)?),
        Operator::I32Load8U { memarg } => IrOp::I32Load8U(off32(memarg.offset)?),
        Operator::I32Load16S { memarg } => IrOp::I32Load16S(off32(memarg.offset)?),
        Operator::I32Load16U { memarg } => IrOp::I32Load16U(off32(memarg.offset)?),
        Operator::I64Load8S { memarg } => IrOp::I64Load8S(off32(memarg.offset)?),
        Operator::I64Load8U { memarg } => IrOp::I64Load8U(off32(memarg.offset)?),
        Operator::I64Load16S { memarg } => IrOp::I64Load16S(off32(memarg.offset)?),
        Operator::I64Load16U { memarg } => IrOp::I64Load16U(off32(memarg.offset)?),
        Operator::I64Load32S { memarg } => IrOp::I64Load32S(off32(memarg.offset)?),
        Operator::I64Load32U { memarg } => IrOp::I64Load32U(off32(memarg.offset)?),
        Operator::I32Store { memarg } | Operator::F32Store { memarg } => {
            IrOp::I32Store(off32(memarg.offset)?)
        }
        Operator::I64Store { memarg } | Operator::F64Store { memarg } => {
            IrOp::I64Store(off32(memarg.offset)?)
        }
        Operator::I32Store8 { memarg } => IrOp::I32Store8(off32(memarg.offset)?),
        Operator::I32Store16 { memarg } => IrOp::I32Store16(off32(memarg.offset)?),
        Operator::I64Store8 { memarg } => IrOp::I64Store8(off32(memarg.offset)?),
        Operator::I64Store16 { memarg } => IrOp::I64Store16(off32(memarg.offset)?),
        Operator::I64Store32 { memarg } => IrOp::I64Store32(off32(memarg.offset)?),
        Operator::MemorySize { .. } => IrOp::MemorySize,
        Operator::MemoryGrow { .. } => IrOp::MemoryGrow,
        Operator::MemoryCopy { .. } => IrOp::MemoryCopy,
        Operator::MemoryFill { .. } => IrOp::MemoryFill,

        Operator::I32Const { value } => IrOp::I32Const(value),
        Operator::I64Const { value } => IrOp::I64Const(value),
        Operator::F32Const { value } => IrOp::I32Const(value.bits() as i32),
        Operator::F64Const { value } => IrOp::I64Const(value.bits() as i64),

        Operator::I32Eqz => IrOp::I32Eqz,
        Operator::I32Eq => IrOp::I32Eq,
        Operator::I32Ne => IrOp::I32Ne,
        Operator::I32LtS => IrOp::I32LtS,
        Operator::I32LtU => IrOp::I32LtU,
        Operator::I32GtS => IrOp::I32GtS,
        Operator::I32GtU => IrOp::I32GtU,
        Operator::I32LeS => IrOp::I32LeS,
        Operator::I32LeU => IrOp::I32LeU,
        Operator::I32GeS => IrOp::I32GeS,
        Operator::I32GeU => IrOp::I32GeU,

        Operator::I64Eqz => IrOp::I64Eqz,
        Operator::I64Eq => IrOp::I64Eq,
        Operator::I64Ne => IrOp::I64Ne,
        Operator::I64LtS => IrOp::I64LtS,
        Operator::I64LtU => IrOp::I64LtU,
        Operator::I64GtS => IrOp::I64GtS,
        Operator::I64GtU => IrOp::I64GtU,
        Operator::I64LeS => IrOp::I64LeS,
        Operator::I64LeU => IrOp::I64LeU,
        Operator::I64GeS => IrOp::I64GeS,
        Operator::I64GeU => IrOp::I64GeU,

        Operator::I32Clz => IrOp::I32Clz,
        Operator::I32Ctz => IrOp::I32Ctz,
        Operator::I32Popcnt => IrOp::I32Popcnt,
        Operator::I32Add => IrOp::I32Add,
        Operator::I32Sub => IrOp::I32Sub,
        Operator::I32Mul => IrOp::I32Mul,
        Operator::I32DivS => IrOp::I32DivS,
        Operator::I32DivU => IrOp::I32DivU,
        Operator::I32RemS => IrOp::I32RemS,
        Operator::I32RemU => IrOp::I32RemU,
        Operator::I32And => IrOp::I32And,
        Operator::I32Or => IrOp::I32Or,
        Operator::I32Xor => IrOp::I32Xor,
        Operator::I32Shl => IrOp::I32Shl,
        Operator::I32ShrS => IrOp::I32ShrS,
        Operator::I32ShrU => IrOp::I32ShrU,
        Operator::I32Rotl => IrOp::I32Rotl,
        Operator::I32Rotr => IrOp::I32Rotr,

        Operator::I64Clz => IrOp::I64Clz,
        Operator::I64Ctz => IrOp::I64Ctz,
        Operator::I64Popcnt => IrOp::I64Popcnt,
        Operator::I64Add => IrOp::I64Add,
        Operator::I64Sub => IrOp::I64Sub,
        Operator::I64Mul => IrOp::I64Mul,
        Operator::I64DivS => IrOp::I64DivS,
        Operator::I64DivU => IrOp::I64DivU,
        Operator::I64RemS => IrOp::I64RemS,
        Operator::I64RemU => IrOp::I64RemU,
        Operator::I64And => IrOp::I64And,
        Operator::I64Or => IrOp::I64Or,
        Operator::I64Xor => IrOp::I64Xor,
        Operator::I64Shl => IrOp::I64Shl,
        Operator::I64ShrS => IrOp::I64ShrS,
        Operator::I64ShrU => IrOp::I64ShrU,
        Operator::I64Rotl => IrOp::I64Rotl,
        Operator::I64Rotr => IrOp::I64Rotr,

        Operator::I32WrapI64 => IrOp::I32WrapI64,
        Operator::I64ExtendI32S => IrOp::I64ExtendI32S,
        Operator::I64ExtendI32U => IrOp::I64ExtendI32U,
        Operator::I32Extend8S => IrOp::I32Extend8S,
        Operator::I32Extend16S => IrOp::I32Extend16S,
        Operator::I64Extend8S => IrOp::I64Extend8S,
        Operator::I64Extend16S => IrOp::I64Extend16S,
        Operator::I64Extend32S => IrOp::I64Extend32S,

        Operator::I32ReinterpretF32
        | Operator::F32ReinterpretI32
        | Operator::I64ReinterpretF64
        | Operator::F64ReinterpretI64 => IrOp::Nop,
        Operator::F32Neg => IrOp::F32Neg,
        Operator::F32Abs => IrOp::F32Abs,
        Operator::F64Neg => IrOp::F64Neg,
        Operator::F64Abs => IrOp::F64Abs,

        // Dead float operations in unreached `serde_json::Number` branches keep exact stack discipline:
        Operator::F32Ceil
        | Operator::F32Floor
        | Operator::F32Trunc
        | Operator::F32Nearest
        | Operator::F32Sqrt
        | Operator::F64Ceil
        | Operator::F64Floor
        | Operator::F64Trunc
        | Operator::F64Nearest
        | Operator::F64Sqrt
        | Operator::F32DemoteF64
        | Operator::F64PromoteF32
        | Operator::I32TruncF32S
        | Operator::I32TruncF32U
        | Operator::I32TruncF64S
        | Operator::I32TruncF64U
        | Operator::I64TruncF32S
        | Operator::I64TruncF32U
        | Operator::I64TruncF64S
        | Operator::I64TruncF64U
        | Operator::I32TruncSatF32S
        | Operator::I32TruncSatF32U
        | Operator::I32TruncSatF64S
        | Operator::I32TruncSatF64U
        | Operator::I64TruncSatF32S
        | Operator::I64TruncSatF32U
        | Operator::I64TruncSatF64S
        | Operator::I64TruncSatF64U
        | Operator::F32ConvertI32S
        | Operator::F32ConvertI32U
        | Operator::F32ConvertI64S
        | Operator::F32ConvertI64U
        | Operator::F64ConvertI32S
        | Operator::F64ConvertI32U
        | Operator::F64ConvertI64S
        | Operator::F64ConvertI64U => IrOp::DeadFloatUnary,

        Operator::F32Add
        | Operator::F32Sub
        | Operator::F32Mul
        | Operator::F32Div
        | Operator::F32Min
        | Operator::F32Max
        | Operator::F32Copysign
        | Operator::F64Add
        | Operator::F64Sub
        | Operator::F64Mul
        | Operator::F64Div
        | Operator::F64Min
        | Operator::F64Max
        | Operator::F64Copysign => IrOp::DeadFloatBinaryToFloat,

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
        | Operator::F64Ge => IrOp::DeadFloatBinaryToI32,

        other => bail!("unsupported WebAssembly instruction for 65C816 AOT: {other:?}"),
    })
}
