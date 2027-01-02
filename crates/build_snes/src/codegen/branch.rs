//! Code that jumps when values compare in some way.

use super::*;

impl Gen<'_> {
    /// Jumps to `label` when `cond` is not zero, or when it is.
    pub(super) fn branch(&mut self, cond: Val, when: bool, label: Label) {
        if let Some(c) = self.facts.constants[cond as usize] {
            self.spill();
            if (c != 0) == when {
                self.code.ins.push(Ins::Jump(label));
            }
            return;
        }
        if self.plan.late[cond as usize] {
            return self.decide(self.plan.def[cond as usize], when, label);
        }
        self.compare(
            if when { BinOp::Ne } else { BinOp::Eq },
            cond,
            None,
            self.words(cond),
            label,
        );
    }

    /// Jumps to `label` when the condition that the instruction at `at` makes is `when`.
    pub(super) fn decide(&mut self, at: usize, when: bool, label: Label) {
        match self.program.module.funcs[self.index].insts[at] {
            Inst::Un {
                op: UnOp::Eqz, a, ..
            } => self.branch(a, !when, label),
            Inst::Bin { op, a, b, .. } if matches!(op, BinOp::And | BinOp::Or) => {
                if (op == BinOp::Or) == when {
                    self.branch(a, when, label);
                    self.branch(b, when, label);
                } else {
                    let skip = self.code.label();
                    self.branch(a, !when, skip);
                    self.branch(b, when, label);
                    self.spill();
                    self.here(skip);
                }
            }
            Inst::Bin { op, wide, a, b, .. } => {
                let op = if when { op } else { opposite(op) };
                self.compare_signed(op, wide, a, b, label);
            }
            _ => {}
        }
    }

    pub(super) fn compare_signed(&mut self, op: BinOp, wide: bool, a: Val, b: Val, label: Label) {
        use BinOp::*;
        let top = if wide { 63 } else { 31 };
        let positive = |v: Val| self.facts.max[v as usize] >> top == 0;
        let unsigned = match op {
            LtS => LtU,
            GtS => GtU,
            LeS => LeU,
            GeS => GeU,
            other => other,
        };
        let op = if positive(a) && positive(b) {
            unsigned
        } else {
            op
        };
        let signed = op != unsigned;
        let count = match signed {
            true => {
                if wide {
                    4
                } else {
                    2
                }
            }
            false => self.words(a).max(self.words(b)).max(1),
        };
        // Only "less" and "not less" are left, with the sides changed where that is needed.
        let (op, a, b) = match op {
            GtU | GtS => (if signed { LtS } else { LtU }, b, a),
            LeU | LeS => (if signed { GeS } else { GeU }, b, a),
            op => (op, a, b),
        };
        if matches!(op, LtS | GeS) && self.facts.constants[b as usize] == Some(0) {
            let sign = self.src(a, count - 1);
            self.sign_test(sign, if op == LtS { BMI } else { BPL }, label);
            return;
        }
        if let (LtU | GeU, Some(c)) = (op, self.facts.constants[a as usize])
            && c < 0xFFFF
            && count == 1
        {
            // c < b is b >= c + 1, which needs no number in the accumulator.
            self.lda(self.src(b, 0));
            self.with("cmp", Src::Imm(c as u16 + 1));
            self.spill();
            self.jump(if op == LtU { BCS } else { BCC }, label);
            return;
        }
        self.compare(op, a, Some(b), count, label);
    }

    pub(super) fn sign_test(&mut self, src: Src, jump: u8, label: Label) {
        let fresh = src == Src::A || self.a.holds(src);
        self.lda(src);
        if fresh && !self.flags {
            self.with("cmp", Src::Imm(0));
        }
        self.spill();
        self.jump(jump, label);
    }

    /// Jumps when `a` compares to `b`, or to zero, as `op` says. `op` is one of `Eq`, `Ne`, `Lt` and `Ge`.
    pub(super) fn compare(
        &mut self,
        op: BinOp,
        a: Val,
        b: Option<Val>,
        count: usize,
        label: Label,
    ) {
        let (mut a, mut b) = (
            a,
            b.filter(|b| self.facts.constants[*b as usize] != Some(0)),
        );
        let equal = matches!(op, BinOp::Eq | BinOp::Ne);
        if equal && let Some(other) = b {
            let second = (0..count).any(|i| self.src(other, i) == Src::A);
            if second || self.facts.constants[a as usize].is_some() {
                (a, b) = (other, Some(a));
            }
        }
        if equal && b.is_none_or(|b| self.facts.constants[b as usize] == Some(0)) {
            let mut words: Vec<Src> = self.sources(a, count.max(1));
            words.sort_by_key(|w| *w != Src::A);
            words.retain(|w| *w != Src::Imm(0));
            let first = words.first().copied().unwrap_or(Src::Imm(0));
            let jump = if op == BinOp::Eq { BEQ } else { BNE };
            if words.len() > 1 {
                self.lda(first);
                for word in &words[1..] {
                    self.with("ora", *word);
                }
                self.spill();
                self.jump(jump, label);
            } else {
                self.sign_test(first, jump, label);
            }
            return;
        }
        let other = |gen_: &Self, i: usize| b.map_or(Src::Imm(0), |b| gen_.src(b, i));
        let in_b = (0..count).any(|i| other(self, i) == Src::A);
        let late_a = (1..count).any(|i| self.src(a, i) == Src::A);
        if in_b || late_a && !equal {
            self.spill();
        }
        if equal {
            let skip = self.code.label();
            let mut order: Vec<usize> = (0..count).collect();
            order.sort_by_key(|i| self.src(a, *i) != Src::A);
            for (n, i) in order.iter().enumerate() {
                self.lda(self.src(a, *i));
                self.with("cmp", other(self, *i));
                self.spill();
                let last = n + 1 == count;
                match op {
                    BinOp::Eq if last => self.jump(BEQ, label),
                    BinOp::Eq => self.jump(BNE, skip),
                    _ => self.jump(BNE, label),
                }
            }
            if op == BinOp::Eq && count > 1 {
                self.here(skip);
            }
            return;
        }
        let signed = matches!(op, BinOp::LtS | BinOp::GeS);
        self.lda(self.src(a, 0));
        self.with("cmp", other(self, 0));
        for i in 1..count {
            self.lda(self.src(a, i));
            self.with("sbc", other(self, i));
        }
        self.spill();
        if signed {
            let same = self.code.label();
            self.jump(BVC, same);
            self.code.imm("eor", 0x8000);
            self.code.here(same);
            self.a.set(Src::A);
            self.jump(if op == BinOp::LtS { BMI } else { BPL }, label);
        } else {
            self.jump(if op == BinOp::LtU { BCC } else { BCS }, label);
        }
    }
}

fn opposite(op: BinOp) -> BinOp {
    use BinOp::*;
    match op {
        Eq => Ne,
        Ne => Eq,
        LtU => GeU,
        GeU => LtU,
        LtS => GeS,
        GeS => LtS,
        GtU => LeU,
        LeU => GtU,
        GtS => LeS,
        LeS => GtS,
        other => other,
    }
}
