//! What the compiler knows about the values of a program before it writes code: how large each can get, and how many of
//! its low bits anything looks at. A 16-bit CPU needs half the work for a value whose upper half is zero or unused.

use crate::wasm_ir::{BinOp, Inst, UnOp, Val, ValWidth, WasmModule};

/// The facts of one function.
#[derive(Clone, Debug, Default)]
pub struct FuncFacts {
    /// The largest number each value and variable can be, as unsigned.
    pub max: Vec<u64>,
    pub var_max: Vec<u64>,
    /// How many low bits of each value and variable are used. 0 when nothing needs it.
    pub bits: Vec<u8>,
    pub var_bits: Vec<u8>,
    /// The values that are constants.
    pub constants: Vec<Option<u64>>,
    /// The values that are the stack pointer less a constant: a new frame on the stack of the program.
    pub frame: Vec<bool>,
}

/// The facts of a program.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub funcs: Vec<FuncFacts>,
    /// The largest result of each function, and the bits of it that are used.
    pub result_max: Vec<u64>,
    pub result_bits: Vec<u8>,
    pub global_max: Vec<u64>,
    pub global_bits: Vec<u8>,
    /// Functions in the table, or called from outside.
    pub open: Vec<bool>,
    /// The memory has at most 64 KiB, so 16 bits are an address.
    pub small: bool,
}

/// The largest number that `width` holds.
pub fn full(width: ValWidth) -> u64 {
    match width {
        ValWidth::B32 => 0xFFFF_FFFF,
        ValWidth::B64 => u64::MAX,
    }
}

fn wide_full(wide: bool) -> u64 {
    if wide { u64::MAX } else { 0xFFFF_FFFF }
}

fn bits_of(max: u64) -> u8 {
    64 - max.leading_zeros() as u8
}

/// The next number of the form `2^n - 1`.
fn round_up(max: u64) -> u64 {
    match bits_of(max) {
        0 => 0,
        bits => u64::MAX >> (64 - bits),
    }
}

/// How often a variable may grow before it is taken to be able to hold anything.
const PATIENCE: u8 = 5;

impl Facts {
    /// Finds the facts of `module`, whose global 0 is the stack pointer when `stack_top` gives its first value.
    pub fn of(module: &WasmModule, small: bool, stack_top: Option<u64>) -> Facts {
        let count = module.funcs.len();
        let mut open = vec![false; count];
        let named = module.exports.values().chain(module.start_func.iter());
        for func in module.table.iter().flatten().chain(named) {
            open[*func as usize] = true;
        }
        let mut facts = Facts {
            funcs: vec![FuncFacts::default(); count],
            result_max: vec![0; count],
            result_bits: open.iter().map(|o| if *o { 64 } else { 0 }).collect(),
            global_max: module.globals.iter().map(|g| g.init).collect(),
            global_bits: vec![0; module.globals.len()],
            open,
            small,
        };
        if let Some(top) = stack_top {
            (facts.global_max[0], facts.global_bits[0]) = (top, 16);
        }
        let mut patience = Vec::new();
        for (func, f) in facts.funcs.iter_mut().zip(&module.funcs) {
            let params = module.sigs[f.sig_idx as usize].params.len();
            *func = FuncFacts {
                max: vec![0; f.values as usize],
                var_max: vec![0; f.vars.len()],
                bits: vec![0; f.values as usize],
                var_bits: vec![0; f.vars.len()],
                constants: vec![None; f.values as usize],
                frame: vec![false; f.values as usize],
            };
            let mut stack_pointer = vec![false; f.values as usize];
            for inst in &f.insts {
                match inst {
                    Inst::Const { out, value } => func.constants[*out as usize] = Some(*value),
                    Inst::GlobalGet { out, global: 0 } => {
                        stack_pointer[*out as usize] = stack_top.is_some();
                    }
                    Inst::Bin {
                        out,
                        op: BinOp::Sub,
                        a,
                        b,
                        ..
                    } => {
                        let constant = func.constants[*b as usize].is_some();
                        func.frame[*out as usize] = stack_pointer[*a as usize] && constant;
                    }
                    _ => {}
                }
            }
            patience.push(vec![0u8; f.vars.len()]);
            if facts.open[patience.len() - 1] {
                for (max, width) in func.var_max.iter_mut().zip(&f.vars).take(params) {
                    *max = full(*width);
                }
            }
        }
        while (0..count).fold(false, |changed, f| {
            facts.grow(module, f, &mut patience, stack_top) | changed
        }) {}
        while (0..count)
            .rev()
            .fold(false, |changed, f| facts.demand(module, f) | changed)
        {}
        facts
    }

    /// One pass over function `f` for `max`. True when something outside its values changed.
    fn grow(
        &mut self,
        module: &WasmModule,
        f: usize,
        patience: &mut [Vec<u8>],
        stack_top: Option<u64>,
    ) -> bool {
        let func = &module.funcs[f];
        let mut changed = false;
        let mut raise = |facts: &mut Facts, f: usize, var: usize, max: u64| {
            let width = full(module.funcs[f].vars[var]);
            let old = facts.funcs[f].var_max[var];
            if max.min(width) > old {
                patience[f][var] += 1;
                let rounded = round_up(max).min(width);
                let new = if patience[f][var] > PATIENCE {
                    width
                } else {
                    rounded
                };
                facts.funcs[f].var_max[var] = new;
                changed = true;
            }
        };
        let mut others = false;
        for inst in &func.insts {
            let max = |v: &Val| self.funcs[f].max[*v as usize];
            match inst {
                Inst::Set { var, val } => {
                    let new = max(val);
                    raise(self, f, *var as usize, new);
                }
                Inst::GlobalSet { global, val } => {
                    let (g, new) = (*global as usize, round_up(max(val)));
                    if new > self.global_max[g] && !(g == 0 && stack_top.is_some()) {
                        self.global_max[g] = new;
                        others = true;
                    }
                }
                Inst::Return { val: Some(val) } => {
                    let new = round_up(max(val));
                    if new > self.result_max[f] {
                        self.result_max[f] = new;
                        others = true;
                    }
                }
                Inst::Call { func, args, .. } => {
                    for (i, arg) in args.iter().enumerate() {
                        let new = self.funcs[f].max[*arg as usize];
                        raise(self, *func as usize, i, new);
                    }
                }
                _ => {}
            }
            if let Some(out) = inst.out() {
                self.funcs[f].max[out as usize] = self.largest(module, f, inst);
            }
        }
        changed | others
    }

    fn largest(&self, module: &WasmModule, f: usize, inst: &Inst) -> u64 {
        let max = |v: &Val| self.funcs[f].max[*v as usize];
        match inst {
            Inst::Const { value, .. } => *value,
            Inst::Get { var, .. } => self.funcs[f].var_max[*var as usize],
            Inst::Bin {
                out,
                op,
                wide,
                a,
                b,
            } => {
                if self.funcs[f].frame[*out as usize] {
                    return max(a).saturating_sub(max(b));
                }
                let exact = self.funcs[f].constants[*b as usize];
                largest_bin(*op, wide_full(*wide), max(a), max(b), exact)
            }
            Inst::Un { op, wide, a, .. } => {
                let (a, full) = (max(a), wide_full(*wide));
                let sign = |bits: u32| if a >> (bits - 1) == 0 { a } else { full };
                match op {
                    UnOp::Eqz => 1,
                    UnOp::Clz | UnOp::Ctz | UnOp::Popcnt => 64,
                    UnOp::Wrap => a.min(0xFFFF_FFFF),
                    UnOp::Widen => a,
                    UnOp::Sign8 => sign(8),
                    UnOp::Sign16 => sign(16),
                    UnOp::Sign32 => sign(32),
                }
            }
            Inst::Load {
                bytes,
                signed,
                wide,
                ..
            } => match (signed, bytes) {
                (true, _) => wide_full(*wide),
                (false, 8) => u64::MAX,
                (false, bytes) => (1 << (8 * bytes)) - 1,
            },
            Inst::Select { a, b, .. } => max(a).max(max(b)),
            Inst::GlobalGet { global, .. } => self.global_max[*global as usize],
            Inst::Call { func, .. } => self.result_max[*func as usize],
            Inst::CallIndirect { sig, .. } => module.sigs[*sig as usize]
                .results
                .first()
                .map_or(0, |w| full(*w)),
            Inst::MemorySize { .. } => 0xFFFF,
            _ => 0xFFFF_FFFF,
        }
    }

    /// One pass over function `f`, backwards, for `bits`. True when something outside its values changed.
    fn demand(&mut self, module: &WasmModule, f: usize) -> bool {
        let func = &module.funcs[f];
        let address = if self.small { 16 } else { 32 };
        let mut changed = false;
        self.funcs[f].bits.fill(0);
        for inst in func.insts.iter().rev() {
            let out = inst.out().map_or(0, |v| self.funcs[f].bits[v as usize]);
            if inst.pure() && out == 0 {
                continue;
            }
            let mut need: Vec<(Val, u8)> = Vec::new();
            match inst {
                Inst::Get { var, .. } => {
                    let bits = &mut self.funcs[f].var_bits[*var as usize];
                    changed |= out > *bits;
                    *bits = out.max(*bits);
                }
                Inst::GlobalGet { global, .. } => {
                    let bits = &mut self.global_bits[*global as usize];
                    changed |= out > *bits;
                    *bits = out.max(*bits);
                }
                Inst::Set { var, val } => {
                    need.push((*val, self.funcs[f].var_bits[*var as usize]));
                }
                Inst::GlobalSet { global, val } => {
                    need.push((*val, self.global_bits[*global as usize]));
                }
                Inst::Return { val: Some(val) } => need.push((*val, self.result_bits[f])),
                Inst::Call { func, args, .. } => {
                    let bits = &mut self.result_bits[*func as usize];
                    changed |= out > *bits;
                    *bits = out.max(*bits);
                    let params = &self.funcs[*func as usize].var_bits;
                    need.extend(args.iter().copied().zip(params.iter().copied()));
                }
                Inst::Bin { op, wide, a, b, .. } => {
                    let exact = self.funcs[f].constants[*b as usize];
                    let (x, y) = needed_bin(*op, if *wide { 64 } else { 32 }, out, exact);
                    need.extend([(*a, x), (*b, y)]);
                }
                Inst::Un { op, a, .. } => need.push((
                    *a,
                    match op {
                        UnOp::Wrap | UnOp::Widen => out.min(32),
                        UnOp::Sign8 => out.min(8),
                        UnOp::Sign16 => out.min(16),
                        UnOp::Sign32 => out.min(32),
                        _ => 64,
                    },
                )),
                Inst::Select { a, b, cond, .. } => {
                    need.extend([(*a, out), (*b, out), (*cond, 32)]);
                }
                Inst::Load { addr, .. } => need.push((*addr, address)),
                Inst::Store {
                    bytes, addr, val, ..
                } => {
                    need.extend([(*addr, address), (*val, 8 * bytes)]);
                }
                Inst::Copy { to, from, len } => {
                    need.extend([(*to, address), (*from, address), (*len, 32)]);
                }
                Inst::Fill { to, byte, len } => {
                    need.extend([(*to, address), (*byte, 8), (*len, 32)]);
                }
                _ => need.extend(inst.uses().into_iter().map(|v| (v, 64))),
            }
            let bits = &mut self.funcs[f].bits;
            for (val, n) in need {
                let at = &mut bits[val as usize];
                *at = n.max(*at);
            }
        }
        changed
    }
}

fn largest_bin(op: BinOp, full: u64, a: u64, b: u64, exact: Option<u64>) -> u64 {
    use BinOp::*;
    let fits = |v: Option<u64>| v.filter(|v| *v <= full).unwrap_or(full);
    let shift = exact.map(|c| c & if full == u64::MAX { 63 } else { 31 });
    let positive = a <= full / 2 && b <= full / 2;
    match op {
        op if op.compares() => 1,
        Add => fits(a.checked_add(b)),
        Mul => fits(a.checked_mul(b)),
        And => a.min(b),
        Or | Xor => round_up(a | b),
        Shl => shift.map_or(full, |c| fits(u64::try_from(u128::from(a) << c).ok())),
        ShrU => shift.map_or(a, |c| a >> c),
        ShrS if a <= full / 2 => shift.map_or(a, |c| a >> c),
        DivU => a,
        RemU => a.min(b.saturating_sub(1)),
        DivS if positive => a,
        RemS if positive => a.min(b.saturating_sub(1)),
        _ => full,
    }
}

/// The bits that `op` needs of its operands for `out` bits of its result.
fn needed_bin(op: BinOp, width: u8, out: u8, exact: Option<u64>) -> (u8, u8) {
    use BinOp::*;
    let out = out.min(width);
    let shift = exact.map(|c| (c & u64::from(width - 1)) as u8);
    match (op, shift) {
        (Add | Sub | Mul | Or | Xor, _) => (out, out),
        (And, _) => (out.min(exact.map_or(64, bits_of)), out),
        (Shl, Some(c)) => (out.saturating_sub(c), 8),
        (Shl, None) => (out, 8),
        (ShrU, Some(c)) => ((out + c).min(width), 8),
        // As long as nothing looks at the copies of the sign.
        (ShrS, Some(c)) if out + c <= width => (out + c, 8),
        (ShrU | ShrS | Rotl | Rotr, _) => (width, 8),
        _ => (width, width),
    }
}

impl FuncFacts {
    /// How many 16-bit words value `v` takes: those that can be something other than zero and that are used.
    pub fn words(&self, v: Val) -> usize {
        words(self.max[v as usize], self.bits[v as usize])
    }

    pub fn var_words(&self, var: u32) -> usize {
        words(self.var_max[var as usize], self.var_bits[var as usize])
    }
}

pub fn words(max: u64, bits: u8) -> usize {
    usize::from(bits_of(max).min(bits)).div_ceil(16)
}
