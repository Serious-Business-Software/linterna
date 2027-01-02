//! WebAssembly module parser producing a validated IR for WDC 65C816 AOT compilation.

use crate::wasm_lower::Lower;
use anyhow::{Result, bail, ensure};
use std::collections::BTreeMap;
use wasmparser::{
    CompositeInnerType, ConstExpr, DataKind, ElementItems, ElementKind, Encoding, ExternalKind,
    Operator, Parser, Payload, TypeRef, ValType,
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
    /// Where the bytes are in the file.
    pub place: u32,
}

/// A function as a list of instructions whose operands are the values of earlier ones. Each value has one instruction
/// that makes it; `Var`s are the locals, and the results of blocks.
#[derive(Clone, Debug)]
pub struct FuncIr {
    pub sig_idx: u32,
    /// The parameters come first.
    pub vars: Vec<ValWidth>,
    /// The number of the place in memory that each has. Those with the same one are never needed at the same time.
    pub homes: Vec<Var>,
    pub insts: Vec<Inst>,
    /// Where the operator of each instruction is in the file.
    pub places: Vec<u32>,
    /// How many values there are.
    pub values: u32,
}

pub type Val = u32;
pub type Var = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    DivU,
    DivS,
    RemU,
    RemS,
    And,
    Or,
    Xor,
    Shl,
    ShrU,
    ShrS,
    Rotl,
    Rotr,
    Eq,
    Ne,
    LtU,
    LtS,
    GtU,
    GtS,
    LeU,
    LeS,
    GeU,
    GeS,
}

impl BinOp {
    pub fn compares(self) -> bool {
        use BinOp::*;
        matches!(
            self,
            Eq | Ne | LtU | LtS | GtU | GtS | LeU | LeS | GeU | GeS
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Eqz,
    Clz,
    Ctz,
    Popcnt,
    /// The low 32 bits of a 64-bit value.
    Wrap,
    /// 32 bits to 64 with zeros.
    Widen,
    /// Copies the sign bit of the lowest 8, 16 or 32 bits upwards.
    Sign8,
    Sign16,
    Sign32,
}

/// Why a game stops. The number is the byte after `BRK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    Unreachable = 1,
    Float = 2,
    Divide = 3,
    Stack = 4,
    Table = 5,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inst {
    Const {
        out: Val,
        value: u64,
    },
    Get {
        out: Val,
        var: Var,
    },
    Set {
        var: Var,
        val: Val,
    },
    /// `wide` operands have 64 bits.
    Bin {
        out: Val,
        op: BinOp,
        wide: bool,
        a: Val,
        b: Val,
    },
    Un {
        out: Val,
        op: UnOp,
        wide: bool,
        a: Val,
    },
    /// Reads `bytes` at `addr + offset`. `aligned` when the address is a multiple of `bytes`.
    Load {
        out: Val,
        bytes: u8,
        signed: bool,
        wide: bool,
        addr: Val,
        offset: u32,
        aligned: bool,
    },
    Store {
        bytes: u8,
        addr: Val,
        val: Val,
        offset: u32,
        aligned: bool,
    },
    Select {
        out: Val,
        a: Val,
        b: Val,
        cond: Val,
    },
    GlobalGet {
        out: Val,
        global: u32,
    },
    GlobalSet {
        global: u32,
        val: Val,
    },
    Call {
        out: Option<Val>,
        func: u32,
        args: Vec<Val>,
    },
    CallIndirect {
        out: Option<Val>,
        sig: u32,
        index: Val,
        args: Vec<Val>,
    },
    MemorySize {
        out: Val,
    },
    MemoryGrow {
        out: Val,
        pages: Val,
    },
    Copy {
        to: Val,
        from: Val,
        len: Val,
    },
    Fill {
        to: Val,
        byte: Val,
        len: Val,
    },
    Block,
    Loop,
    If {
        cond: Val,
    },
    Else,
    End,
    /// To the end of the block `depth` outwards, or to the start of a loop.
    Br {
        depth: u32,
    },
    BrIf {
        cond: Val,
        depth: u32,
    },
    BrTable {
        index: Val,
        depths: Vec<u32>,
        default: u32,
    },
    Return {
        val: Option<Val>,
    },
    Trap(Trap),
}

impl Inst {
    /// The value it makes.
    pub fn out(&self) -> Option<Val> {
        use Inst::*;
        match self {
            Const { out, .. } | Get { out, .. } | Bin { out, .. } | Un { out, .. } => Some(*out),
            Load { out, .. } | Select { out, .. } | GlobalGet { out, .. } => Some(*out),
            MemorySize { out } | MemoryGrow { out, .. } => Some(*out),
            Call { out, .. } | CallIndirect { out, .. } => *out,
            _ => None,
        }
    }

    /// The values it uses.
    pub fn uses(&self) -> Vec<Val> {
        use Inst::*;
        match self {
            Set { val, .. } | GlobalSet { val, .. } => vec![*val],
            Bin { a, b, .. } => vec![*a, *b],
            Un { a, .. } => vec![*a],
            Load { addr, .. } => vec![*addr],
            Store { addr, val, .. } => vec![*addr, *val],
            Select { a, b, cond, .. } => vec![*a, *b, *cond],
            Call { args, .. } => args.clone(),
            CallIndirect { index, args, .. } => [&args[..], &[*index]].concat(),
            MemoryGrow { pages, .. } => vec![*pages],
            Copy { to, from, len } => vec![*to, *from, *len],
            Fill { to, byte, len } => vec![*to, *byte, *len],
            If { cond } | BrIf { cond, .. } => vec![*cond],
            BrTable { index, .. } => vec![*index],
            Return { val } => val.iter().copied().collect(),
            _ => Vec::new(),
        }
    }

    /// Whether it does nothing but make its value.
    pub fn pure(&self) -> bool {
        use Inst::*;
        match self {
            Const { .. } | Get { .. } | Un { .. } | Load { .. } | Select { .. } => true,
            GlobalGet { .. } | MemorySize { .. } => true,
            Bin { op, .. } => !matches!(op, BinOp::DivU | BinOp::DivS | BinOp::RemU | BinOp::RemS),
            _ => false,
        }
    }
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
    /// Where the linker says that the memory it gave to statics and the stack ends.
    pub heap_base: Option<u32>,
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
        let mut heap_base = None;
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
                        if exp.kind == ExternalKind::Global && exp.name == "__heap_base" {
                            heap_base = Some(exp.index);
                        }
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
                                    place: (seg.range.end - seg.data.len()) as u32,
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
            let sig: &FuncSig = sigs
                .get(sig_idx as usize)
                .ok_or_else(|| anyhow::anyhow!("invalid function signature index {sig_idx}"))?;
            let mut vars = sig.params.clone();
            for local in body.get_locals_reader()? {
                let (count, ty) = local?;
                vars.extend(vec![ValWidth::of(ty)?; count as usize]);
            }
            let returns = !sig.results.is_empty();
            let mut lower = Lower::new(&sigs, &func_sig_indices, returns, vars);
            let mut reader = body.get_operators_reader()?;
            let mut places = vec![0; lower.insts.len()];
            while !reader.eof() {
                let place = reader.original_position() as u32;
                lower.operator(reader.read()?)?;
                places.resize(lower.insts.len(), place);
            }
            funcs.push(FuncIr {
                sig_idx,
                homes: (0..lower.vars.len() as Var).collect(),
                vars: lower.vars,
                insts: lower.insts,
                places,
                values: lower.values,
            });
        }

        let heap_base = heap_base.and_then(|g: u32| first_value(&globals, g));
        Ok(WasmModule {
            sigs,
            funcs,
            globals,
            table,
            data,
            exports,
            start_func,
            initial_pages,
            heap_base,
        })
    }
}

fn first_value(globals: &[GlobalIr], index: u32) -> Option<u32> {
    globals.get(index as usize).map(|g| g.init as u32)
}

impl WasmModule {
    /// The first value of the stack pointer, which the linker makes global 0 of a program that it gives a stack.
    pub fn stack_top(&self) -> Option<u64> {
        let first = self
            .globals
            .first()
            .filter(|g| g.mutable && g.width == ValWidth::B32)?;
        (self.heap_base.is_some() && first.init <= 0x1_0000).then_some(first.init)
    }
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
