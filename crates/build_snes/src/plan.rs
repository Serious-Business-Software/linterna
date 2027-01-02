//! Decides, before the code of a function is written, which of its values need no code of their own, and until when
//! each has to be kept.

use crate::facts::FuncFacts;
use crate::wasm_ir::{BinOp, FuncIr, Inst, UnOp, Val, Var};

pub struct Plan {
    /// The instruction that makes each value.
    pub def: Vec<usize>,
    /// The instruction whose code uses it last.
    pub until: Vec<usize>,
    /// Values that more than one instruction uses.
    pub shared: Vec<bool>,
    /// Conditions that are decided by the branch that asks for them, and numbers whose sign the multiplication adds.
    pub late: Vec<bool>,
    /// Reads of a variable, or a global, that stays as it is until the value is used.
    pub folded: Vec<bool>,
    /// Loads whose user reads the program's memory itself, because nothing changes that before.
    pub lazy: Vec<bool>,
    /// The variable that the next instruction stores the value in.
    pub target: Vec<Option<Var>>,
}

/// For an instruction that only moves the words of a value: the value, and by how many words it moves them up.
pub fn moved(facts: &FuncFacts, inst: &Inst) -> Option<(Val, i32)> {
    match *inst {
        Inst::Un { out, op, a, .. } => {
            let bits = facts.bits[out as usize];
            let same = match op {
                UnOp::Wrap | UnOp::Widen => true,
                UnOp::Sign8 => bits <= 8,
                UnOp::Sign16 => bits <= 16,
                UnOp::Sign32 => bits <= 32,
                _ => false,
            };
            same.then_some((a, 0))
        }
        Inst::Bin { op, wide, a, b, .. } => {
            let c = facts.constants[b as usize]?;
            let width = if wide { 64 } else { 32 };
            let shift = (c % width) as i32;
            let up = match op {
                BinOp::And => {
                    let whole = |i: u32| matches!((c >> (16 * i)) as u16, 0 | 0xFFFF);
                    return (0..4).all(whole).then_some((a, 0));
                }
                BinOp::Shl => shift,
                _ if shifts_zeros(facts, inst) => -shift,
                _ => return None,
            };
            (up % 16 == 0).then_some((a, up / 16))
        }
        _ => None,
    }
}

/// Whether `inst` shifts to the right and nothing can tell that zeros come in.
pub fn shifts_zeros(facts: &FuncFacts, inst: &Inst) -> bool {
    match *inst {
        Inst::Bin {
            op: BinOp::ShrU, ..
        } => true,
        Inst::Bin {
            out,
            op: BinOp::ShrS,
            wide,
            a,
            b,
        } => {
            let width = if wide { 64 } else { 32 };
            let positive = facts.max[a as usize] >> (width - 1) == 0;
            let shift = facts.constants[b as usize].map(|c| c % width);
            let bits = u64::from(facts.bits[out as usize]);
            positive || shift.is_some_and(|c| c + bits <= width)
        }
        _ => false,
    }
}

impl Plan {
    pub fn of(func: &FuncIr, facts: &FuncFacts) -> Plan {
        let count = func.values as usize;
        let mut plan = Plan {
            def: vec![0; count],
            until: vec![0; count],
            shared: vec![false; count],
            late: vec![false; count],
            folded: vec![false; count],
            lazy: vec![false; count],
            target: vec![None; count],
        };
        for (i, inst) in func.insts.iter().enumerate() {
            if let Some(out) = inst.out() {
                plan.def[out as usize] = i;
            }
        }
        let mut user: Vec<Option<usize>> = vec![None; count];
        for (i, inst) in func.insts.iter().enumerate().rev() {
            let mut when = i;
            if let Some(out) = inst.out() {
                let v = out as usize;
                if facts.bits[v] == 0 && inst.pure() {
                    continue;
                }
                if !plan.shared[v]
                    && let Some(at) = user[v]
                {
                    plan.late[v] = plan.decided_by(func, facts, inst, out, at);
                    let stays = !plan.late[v] && moved(facts, inst).is_none();
                    if let Inst::Set { var, .. } = func.insts[at]
                        && at == i + 1
                        && stays
                    {
                        plan.target[v] = Some(var);
                    }
                }
                plan.lazy[v] = plan.can_wait(func, facts, inst, i, user[v]);
                if plan.late[v] || plan.lazy[v] || moved(facts, inst).is_some() {
                    when = plan.until[v];
                }
            }
            for used in inst.uses() {
                let v = used as usize;
                plan.until[v] = plan.until[v].max(when);
                plan.shared[v] |= user[v].is_some();
                user[v] = Some(i);
            }
        }
        plan.fold(func);
        plan
    }

    /// Whether `inst`, the one at `i`, is a load that its only user can do.
    fn can_wait(
        &self,
        func: &FuncIr,
        facts: &FuncFacts,
        inst: &Inst,
        i: usize,
        user: Option<usize>,
    ) -> bool {
        let (
            Inst::Load {
                out,
                bytes,
                signed,
                aligned,
                ..
            },
            Some(user),
        ) = (inst, user)
        else {
            return false;
        };
        let bits = facts.bits[*out as usize];
        // Whatever is above its bytes would need more code.
        let whole = bits <= 8 * bytes || *bytes >= 2 && !signed;
        let until = self.until[*out as usize];
        let quiet =
            |inst: &Inst| inst.pure() || matches!(inst, Inst::Set { .. } | Inst::GlobalSet { .. });
        let copied = match &func.insts[until] {
            // Two aligned places of the same size are one or do not touch, so words can be copied one by one.
            Inst::Store {
                bytes: to,
                aligned: too,
                ..
            } => bits <= 16 || to == bytes && *aligned && *too,
            Inst::Copy { .. } | Inst::Fill { .. } => false,
            _ => true,
        };
        let next_set = user == i + 1 && matches!(func.insts[user], Inst::Set { .. });
        let single = !self.shared[*out as usize] && !next_set;
        single && whole && copied && func.insts[i + 1..until].iter().all(quiet)
    }

    /// Whether the code for `inst`, which makes `out`, is best written by its user at `at`.
    fn decided_by(
        &self,
        func: &FuncIr,
        facts: &FuncFacts,
        inst: &Inst,
        out: Val,
        at: usize,
    ) -> bool {
        match func.insts[at] {
            Inst::Bin {
                op: BinOp::Mul,
                wide: true,
                a,
                b,
                ..
            } => {
                signed_32(func, self, facts, a)
                    && signed_32(func, self, facts, b)
                    && a != b
                    && matches!(
                        inst,
                        Inst::Un {
                            op: UnOp::Sign32,
                            ..
                        }
                    )
            }
            Inst::If { .. } | Inst::BrIf { .. } => self.condition(func, facts, inst),
            Inst::Select { a, b, .. } => a != out && b != out && self.condition(func, facts, inst),
            Inst::Bin {
                out: to,
                op: BinOp::And | BinOp::Or,
                ..
            }
            | Inst::Un {
                out: to,
                op: UnOp::Eqz,
                ..
            } => {
                let asks = self.late[to as usize] && self.condition(func, facts, &func.insts[at]);
                asks && self.condition(func, facts, inst)
            }
            _ => false,
        }
    }

    fn condition(&self, func: &FuncIr, facts: &FuncFacts, inst: &Inst) -> bool {
        match inst {
            Inst::Un { op: UnOp::Eqz, .. } => true,
            Inst::Bin { op, .. } if op.compares() => true,
            Inst::Bin {
                op: BinOp::And | BinOp::Or,
                a,
                b,
                ..
            } => {
                let bit = |v: &Val| facts.max[*v as usize] <= 1;
                let asks =
                    |v: &Val| self.condition(func, facts, &func.insts[self.def[*v as usize]]);
                bit(a) && bit(b) && (asks(a) || asks(b))
            }
            _ => false,
        }
    }

    fn fold(&mut self, func: &FuncIr) {
        let homes = func.homes.iter().max().map_or(0, |h| *h as usize + 1);
        let mut var_sets = vec![Vec::new(); homes];
        let mut global_sets = Vec::new();
        for (i, inst) in func.insts.iter().enumerate() {
            match inst {
                Inst::Set { var, .. } => var_sets[func.homes[*var as usize] as usize].push(i),
                Inst::GlobalSet { .. } | Inst::Call { .. } | Inst::CallIndirect { .. } => {
                    global_sets.push(i);
                }
                _ => {}
            }
        }
        for (i, inst) in func.insts.iter().enumerate() {
            let (out, sets) = match inst {
                Inst::Get { out, var } => (out, &var_sets[func.homes[*var as usize] as usize]),
                Inst::GlobalGet { out, .. } => (out, &global_sets),
                _ => continue,
            };
            let next = sets.partition_point(|s| *s <= i);
            let until = self.until[*out as usize];
            self.folded[*out as usize] = sets.get(next).is_none_or(|s| *s >= until);
        }
    }
}

/// Whether `v` is a 64-bit number made of a signed one of 32 bits.
pub fn signed_32(func: &FuncIr, plan: &Plan, facts: &FuncFacts, v: Val) -> bool {
    match func.insts[plan.def[v as usize]] {
        Inst::Un {
            op: UnOp::Sign32, ..
        } => facts.bits[v as usize] > 32,
        Inst::Const { value, .. } => value as i64 == i64::from(value as i32),
        _ => false,
    }
}
