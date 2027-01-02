//! Writes the 65C816 code of a function. The CPU has one accumulator and two index registers of 16 bits, so a value is
//! worked on word by word, and the compiler remembers what the registers hold to leave out loads.

use crate::asm::{BCC, BCS, BEQ, BMI, BNE, BPL, BVC, Code, Ins, Label, Target};
use crate::facts::{Facts, FuncFacts};
use crate::frames::{A, B, Frames, POINTERS, RESULT, SHARED_ARGS};
use crate::kernel::STACK_LIMIT;
use crate::live::{Live, callees};
use crate::plan::{Plan, moved, shifts_zeros, signed_32};
use crate::runtime::Runtime;
use crate::stacks::Stacks;
use crate::wasm_ir::{BinOp, Inst, Trap, UnOp, Val, WasmModule};
use std::collections::BTreeSet;

mod branch;
mod control;
mod memory;
mod numbers;
mod words;

/// Where the first byte of the program's memory is.
pub const MEMORY: u32 = 0x7E_2000;
/// Its address in the data bank, which is always `$7E` while the program runs.
const NEAR: u32 = 0x2000;

/// Where a word is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Src {
    Imm(u16),
    Mem(u32),
    /// In the program's memory, this far from the address that is the value.
    Prog(Val, u32),
    /// Only in the accumulator.
    A,
}

/// What a register is known to hold: a number, and the same as some places in memory.
#[derive(Clone, Default)]
struct Reg {
    number: Option<u16>,
    places: Vec<u32>,
}

impl Reg {
    fn holds(&self, src: Src) -> bool {
        match src {
            Src::Imm(n) => self.number == Some(n),
            Src::Mem(m) => self.places.contains(&m),
            Src::Prog(..) | Src::A => false,
        }
    }

    fn set(&mut self, src: Src) {
        self.number = None;
        self.places.clear();
        match src {
            Src::Imm(n) => self.number = Some(n),
            Src::Mem(m) => self.places.push(m),
            Src::Prog(..) | Src::A => {}
        }
    }
}

/// How an instruction reaches the program's memory.
#[derive(Clone, Copy)]
enum Way {
    /// An address plus an index register, or nothing.
    Near(u32, &'static str),
    /// The pointer at this address in the direct page, and an offset for Y.
    Far(u32, u32),
}

/// What the code of all functions shares.
pub(crate) struct Program<'a> {
    pub module: &'a WasmModule,
    pub facts: &'a Facts,
    pub runtime: &'a Runtime,
    pub stacks: &'a Stacks,
}

pub(crate) struct Gen<'a> {
    program: &'a Program<'a>,
    frames: &'a mut Frames,
    index: usize,
    facts: &'a FuncFacts,
    plan: Plan,
    live: Live,
    pub code: Code,
    at: usize,
    a: Reg,
    x: Reg,
    y: Reg,
    /// The flags tell whether the accumulator is zero or negative.
    flags: bool,
    last_x: bool,
    pointers: [Option<[Src; 2]>; 2],
    last_pointer: usize,
    place: Vec<[Src; 4]>,
    /// The word that is only in the accumulator.
    waiting: Option<(Val, usize)>,
    free: BTreeSet<u32>,
    taken: Vec<(usize, u32)>,
    blocks: Vec<Block>,
    traps: [Option<Label>; 6],
}

struct Block {
    end: Label,
    /// Where a branch to it goes.
    target: Label,
    other: Option<Label>,
}

pub(crate) fn function(program: &Program<'_>, frames: &mut Frames, index: u32) -> Code {
    let func = &program.module.funcs[index as usize];
    let facts = &program.facts.funcs[index as usize];
    let mut writer = Gen {
        program,
        frames,
        index: index as usize,
        facts,
        plan: Plan::of(func, facts),
        live: Live::of(func),
        code: Code::default(),
        at: 0,
        a: Reg::default(),
        x: Reg::default(),
        y: Reg::default(),
        flags: false,
        last_x: false,
        pointers: [None; 2],
        last_pointer: 0,
        place: vec![[Src::Imm(0); 4]; func.values as usize],
        waiting: None,
        free: BTreeSet::new(),
        taken: Vec::new(),
        blocks: Vec::new(),
        traps: [None; 6],
    };
    writer.start();
    for (at, inst) in func.insts.iter().enumerate() {
        writer.at = at;
        writer.inst(inst);
        let (keep, free): (Vec<_>, Vec<_>) = writer.taken.iter().partition(|(u, _)| *u > at);
        writer.taken = keep;
        writer.free.extend(free.into_iter().map(|(_, slot)| slot));
    }
    for trap in 0..writer.traps.len() {
        if let Some(label) = writer.traps[trap] {
            writer.code.here(label);
            writer.code.bytes(&[0x00, trap as u8]);
        }
    }
    writer.code
}

impl Gen<'_> {
    fn start(&mut self) {
        let func = &self.program.module.funcs[self.index];
        if self.program.stacks.groups[self.index].1 {
            // It can call itself, so only now it shows whether the stacks are long enough.
            self.code.op("tsc");
            self.code.mem("cmp", STACK_LIMIT, "");
            let trap = self.trap(Trap::Stack);
            self.code.ins.push(Ins::Branch(BCC, trap));
            if let Some(least) = self.program.stacks.least(self.index as u32) {
                self.code.mem("lda", self.frames.globals[0].0, "");
                self.code.imm("cmp", least as u16);
                self.code.ins.push(Ins::Branch(BCC, trap));
            }
        }
        let params = self.program.module.sigs[func.sig_idx as usize].params.len();
        for var in self.live.at_start.clone() {
            if var as usize >= params {
                for i in 0..self.frames.funcs[self.index].vars[var as usize].1 {
                    let at = self.var(var, i);
                    self.write(Src::Imm(0), at);
                }
            }
        }
    }

    fn trap(&mut self, trap: Trap) -> Label {
        let at = trap as usize;
        let label = self.traps[at].unwrap_or_else(|| self.code.label());
        self.traps[at] = Some(label);
        label
    }

    /// The address of word `i` of a variable.
    fn var(&self, var: u32, i: usize) -> u32 {
        self.frames.funcs[self.index].vars[var as usize].0 + 2 * i as u32
    }

    fn words(&self, v: Val) -> usize {
        self.facts.words(v)
    }

    fn src(&self, v: Val, i: usize) -> Src {
        if let Some(c) = self.facts.constants[v as usize] {
            return Src::Imm(c.checked_shr(16 * i as u32).unwrap_or(0) as u16);
        }
        if i < self.words(v).min(4) {
            self.place[v as usize][i]
        } else {
            Src::Imm(0)
        }
    }

    fn inst(&mut self, inst: &Inst) {
        if let Some(out) = inst.out() {
            let v = out as usize;
            if inst.pure() && (self.words(out) == 0 || self.plan.late[v]) {
                return;
            }
            if let Some((a, up)) = moved(self.facts, inst) {
                return self.move_words(out, a, up);
            }
            self.keep_operands(out, &inst.uses());
        }
        match *inst {
            Inst::Const { .. } => {}
            Inst::Get { out, var } => {
                let (at, count) = self.frames.funcs[self.index].vars[var as usize];
                self.read(out, at, count);
            }
            Inst::GlobalGet { out, global } => {
                let (at, count) = self.frames.globals[global as usize];
                self.read(out, at, count);
            }
            Inst::Set { var, val } => {
                let count = self.frames.funcs[self.index].vars[var as usize].1;
                if count > 0 && !self.live.useless.contains(&self.at) {
                    let to: Vec<u32> = (0..count).map(|i| self.var(var, i)).collect();
                    self.write_all(&self.sources(val, count), &to);
                }
            }
            Inst::GlobalSet { global, val } => {
                let (at, count) = self.frames.globals[global as usize];
                let to: Vec<u32> = (0..count as u32).map(|i| at + 2 * i).collect();
                self.write_all(&self.sources(val, count), &to);
            }
            Inst::Bin {
                out,
                op,
                wide,
                a,
                b,
            } => self.bin(out, op, wide, a, b),
            Inst::Un { out, op, wide, a } => self.un(out, op, wide, a),
            Inst::Load {
                out,
                bytes,
                signed,
                addr,
                offset,
                ..
            } => {
                self.load(out, bytes, signed, addr, offset);
            }
            Inst::Store {
                bytes,
                addr,
                val,
                offset,
                ..
            } => self.store(bytes, addr, val, offset),
            Inst::Select { out, a, b, cond } => self.select(out, a, b, cond),
            Inst::Call {
                out,
                func,
                ref args,
            } => self.call(out, func, args),
            Inst::CallIndirect {
                out,
                index,
                ref args,
                ..
            } => {
                self.call_indirect(out, index, args);
            }
            Inst::MemorySize { out } => {
                self.place[out as usize][0] = Src::Imm(self.program.module.initial_pages as u16);
            }
            // There is no more memory to give.
            Inst::MemoryGrow { out, .. } => {
                self.place[out as usize][..2].fill(Src::Imm(0xFFFF));
            }
            Inst::Copy { to, from, len } => {
                self.pass_late(&[(to, 2, A), (from, 2, A + 4), (len, 2, B)]);
                self.run(self.program.runtime.copy);
            }
            Inst::Fill { to, byte, len } => {
                self.pass_late(&[(to, 2, A), (byte, 1, A + 4), (len, 2, B)]);
                self.run(self.program.runtime.fill);
            }
            _ => self.control(inst),
        }
    }
}

/// The code that the table for indirect calls leads to: it takes the arguments of function `f` from where a caller that
/// does not know the function leaves them, and fills up the result that such a caller expects.
pub(crate) fn thunk(module: &WasmModule, frames: &Frames, f: u32) -> Code {
    let mut code = Code::default();
    let sig = &module.sigs[module.funcs[f as usize].sig_idx as usize];
    for (i, (at, words)) in frames.funcs[f as usize]
        .vars
        .iter()
        .take(sig.params.len())
        .enumerate()
    {
        for word in 0..*words as u32 {
            code.mem("lda", SHARED_ARGS + 8 * i as u32 + 2 * word, "");
            code.mem("sta", at + 2 * word, "");
        }
    }
    code.ins.push(Ins::Call(Target::Func(f)));
    let wanted = sig
        .results
        .first()
        .map_or(0, |w| usize::from(w.byte_len() / 2));
    let has = frames.results[f as usize];
    if has == 0 && wanted > 0 {
        code.imm("lda", 0);
    }
    for word in has.max(1)..wanted {
        code.mem("stz", RESULT + 2 * word as u32, "");
    }
    code.op("rtl");
    code
}
