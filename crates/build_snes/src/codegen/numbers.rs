//! Code for arithmetic, shifts and bits.

use super::*;

impl Gen<'_> {
    pub(super) fn un(&mut self, out: Val, op: UnOp, wide: bool, a: Val) {
        let count = self.words(out);
        match op {
            UnOp::Eqz => self.truth(out),
            UnOp::Sign8 => {
                self.lda(self.src(a, 0));
                self.with("and", Src::Imm(0xFF));
                self.sign_byte();
                self.result(out, 0);
                self.sign(out, 1, count);
            }
            UnOp::Sign16 | UnOp::Sign32 => {
                let from = if op == UnOp::Sign16 { 1 } else { 2 };
                if (1..from).any(|i| self.src(a, i) == Src::A) {
                    self.spill();
                }
                for i in 0..from {
                    self.lda(self.src(a, i));
                    self.result(out, i);
                }
                self.sign(out, from, count);
            }
            _ => {
                let width = if wide { 4 } else { 2 };
                self.pass_late(&[(a, 4, A)]);
                let runtime = self.program.runtime;
                self.code.imm("ldx", 16 * width);
                self.run(match op {
                    UnOp::Clz => runtime.clz,
                    UnOp::Ctz => runtime.ctz,
                    _ => runtime.popcnt,
                });
                self.result(out, 0);
            }
        }
    }

    /// Makes a condition 0 or 1.
    pub(super) fn truth(&mut self, out: Val) {
        let (yes, end) = (self.code.label(), self.code.label());
        self.decide(self.at, true, yes);
        self.spill();
        self.lda(Src::Imm(0));
        self.code.ins.push(Ins::Jump(end));
        self.here(yes);
        self.lda(Src::Imm(1));
        self.here(end);
        self.result(out, 0);
    }

    pub(super) fn bin(&mut self, out: Val, op: BinOp, wide: bool, a: Val, b: Val) {
        use BinOp::*;
        if op.compares() {
            return self.truth(out);
        }
        let count = self.words(out);
        match op {
            Add | Sub | And | Or | Xor => self.by_word(out, op, a, b, count),
            Mul => self.multiply(out, wide, a, b, count),
            DivU | DivS | RemU | RemS => self.divide(out, op, wide, a, b),
            _ => self.shift(out, op, wide, a, b, count),
        }
    }

    pub(super) fn by_word(&mut self, out: Val, op: BinOp, a: Val, b: Val, count: usize) {
        let code = match op {
            BinOp::Add => "adc",
            BinOp::Sub => "sbc",
            BinOp::And => "and",
            BinOp::Or => "ora",
            _ => "eor",
        };
        if self.src(b, 0) == Src::A && op == BinOp::Sub
            || (1..count).any(|i| self.src(b, i) == Src::A)
        {
            self.spill();
        }
        let home = self.place_in_target(out, 0);
        if let (1, Some(home), Some(step)) = (count, home, self.facts.constants[b as usize])
            && self.src(a, 0) == Src::Mem(home)
            && let Some(step) = match (op, step as u16) {
                (BinOp::Add, 1) | (BinOp::Sub, 0xFFFF) => Some("inc"),
                (BinOp::Sub, 1) | (BinOp::Add, 0xFFFF) => Some("dec"),
                _ => None,
            }
        {
            self.spill();
            self.code.mem(step, home, "");
            self.wrote(home);
            self.flags = false;
            self.place[out as usize][0] = Src::Mem(home);
            return;
        }
        let mut carries = false;
        for i in 0..count {
            let (mut x, mut y) = (self.src(a, i), self.src(b, i));
            if op != BinOp::Sub && (y == Src::A || matches!(x, Src::Imm(_))) {
                std::mem::swap(&mut x, &mut y);
            }
            if y == Src::A {
                // Both are numbers or one is in the accumulator and has to be the second.
                self.spill();
                (x, y) = (self.src(a, i), self.src(b, i));
            }
            let same = match (op, y) {
                (BinOp::And, Src::Imm(n)) => n == 0xFFFF,
                (_, Src::Imm(0)) => op != BinOp::And && !carries,
                _ => false,
            };
            if (op, y) == (BinOp::And, Src::Imm(0)) {
                self.place[out as usize][i] = Src::Imm(0);
                continue;
            }
            self.lda(x);
            match (op, y) {
                _ if same => self.a.set(Src::A),
                (BinOp::Add, Src::Imm(1)) if count == 1 => self.op("inc"),
                (BinOp::Add, Src::Imm(0xFFFF)) if count == 1 => self.op("dec"),
                (BinOp::Sub, Src::Imm(1)) if count == 1 => self.op("dec"),
                (BinOp::Add | BinOp::Sub, _) => {
                    if !carries {
                        self.code.op(if op == BinOp::Add { "clc" } else { "sec" });
                    }
                    carries = true;
                    self.with(code, y);
                }
                _ => self.with(code, y),
            }
            self.result(out, i);
        }
        if self.facts.frame[out as usize] {
            // The program's own stack is at the start of its memory.
            let trap = self.trap(Trap::Stack);
            self.jump(BCC, trap);
        }
    }

    pub(super) fn multiply(&mut self, out: Val, wide: bool, a: Val, b: Val, count: usize) {
        let runtime = self.program.runtime;
        let func = &self.program.module.funcs[self.index];
        // A number whose sign is left to the multiplication has no words of its own, only the one that it comes from.
        let inner = |plan: &Plan, v: Val| match func.insts[plan.def[v as usize]] {
            Inst::Un { a, .. } if plan.late[v as usize] => a,
            _ => v,
        };
        if let (1, Some(c)) = (count, self.facts.constants[b as usize])
            && (c as u16).count_ones() <= 4
            && c as u16 > 0
            && (c as u16) < 0x1000
        {
            let c = c as u16;
            self.lda(self.src(inner(&self.plan, a), 0));
            if c.count_ones() > 1 {
                self.a.set(Src::A);
                self.sta(A);
            }
            for bit in (0..15 - c.leading_zeros()).rev() {
                self.op("asl");
                if c >> bit & 1 == 1 {
                    self.code.op("clc");
                    self.with("adc", Src::Mem(A));
                }
            }
            self.a.set(Src::A);
            self.result(out, 0);
            return;
        }
        let signed = |v: Val| signed_32(func, &self.plan, self.facts, v);
        let (one, two) = (self.words(a).min(count), self.words(b).min(count));
        if wide && signed(a) && signed(b) {
            let (a, b) = (inner(&self.plan, a), inner(&self.plan, b));
            self.pass_late(&[(a, 2, A), (b, 2, B)]);
            self.run(runtime.multiply_signed);
        } else if one <= 1 && two <= 1 {
            self.pass_late(&[(a, 1, A), (b, 1, B)]);
            self.run(if count == 1 {
                runtime.multiply_low
            } else {
                runtime.multiply_16
            });
            if count == 1 {
                self.result(out, 0);
                return;
            }
        } else if count <= 2 {
            self.pass_late(&[(a, 2, A), (b, 2, B)]);
            self.run(runtime.multiply_32);
        } else {
            self.pass_late(&[(a, 4, A), (b, 4, B)]);
            self.run(runtime.multiply_64);
        }
        self.fetch(out, A, 4);
    }

    pub(super) fn divide(&mut self, out: Val, op: BinOp, wide: bool, a: Val, b: Val) {
        let top = if wide { 63 } else { 31 };
        let positive = |v: Val| self.facts.max[v as usize] >> top == 0;
        let signed = matches!(op, BinOp::DivS | BinOp::RemS) && !(positive(a) && positive(b));
        let count = match self.words(a).max(self.words(b)) {
            _ if signed => {
                if wide {
                    4
                } else {
                    2
                }
            }
            0 | 1 => 1,
            2 => 2,
            _ => 4,
        };
        self.pass_late(&[(a, count, A), (b, count, B)]);
        let runtime = self.program.runtime;
        if signed {
            self.code.imm("ldx", u16::from(op == BinOp::DivS));
        }
        self.run(match (count, signed) {
            (1, _) => runtime.divide_16,
            (2, false) => runtime.divide_32,
            (2, true) => runtime.divide_signed_32,
            (_, false) => runtime.divide_64,
            _ => runtime.divide_signed_64,
        });
        let quotient = matches!(op, BinOp::DivU | BinOp::DivS);
        self.fetch(out, if quotient { A } else { B }, count);
    }

    pub(super) fn shift(&mut self, out: Val, op: BinOp, wide: bool, a: Val, b: Val, count: usize) {
        let width = if wide { 4 } else { 2 };
        let inst = &self.program.module.funcs[self.index].insts[self.at];
        let zeros = shifts_zeros(self.facts, inst);
        let shift = self.facts.constants[b as usize].map(|c| c as usize % (16 * width));
        let runtime = self.program.runtime;
        if let Some(c) = shift
            && matches!(op, BinOp::Shl | BinOp::ShrU | BinOp::ShrS)
        {
            return self.shift_constant(out, op == BinOp::Shl, !zeros, width, a, c, count);
        }
        // The count last, since the runtime wants it in X.
        self.pass_late(&[(a, width, A), (b, 1, B)]);
        self.run(match (op, wide) {
            (BinOp::Shl, false) => runtime.shift_left_32,
            (BinOp::Shl, true) => runtime.shift_left_64,
            (BinOp::ShrU, false) => runtime.shift_right_32,
            (BinOp::ShrU, true) => runtime.shift_right_64,
            (BinOp::ShrS, false) => runtime.shift_signed_32,
            (BinOp::ShrS, true) => runtime.shift_signed_64,
            (BinOp::Rotl, false) => runtime.rotate_left_32,
            (BinOp::Rotl, true) => runtime.rotate_left_64,
            (_, false) => runtime.rotate_right_32,
            (_, true) => runtime.rotate_right_64,
        });
        self.fetch(out, A, 4);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn shift_constant(
        &mut self,
        out: Val,
        left: bool,
        signed: bool,
        width: usize,
        a: Val,
        c: usize,
        count: usize,
    ) {
        let (whole, rest) = (c / 16, c % 16);
        // The words of the result that have bits of `a`, and where those come from before the last bits move.
        let one = if left {
            count == 1
        } else {
            !signed && self.words(a) <= whole + 1
        };
        if one {
            let from = if left && whole > 0 { 4 } else { whole };
            self.lda(self.src(a, from));
            self.shift_word(left, rest);
            self.result(out, 0);
            return;
        }
        if signed && !left && c == 16 * width - 1 {
            self.lda(self.src(a, width - 1));
            return self.sign(out, 0, count);
        }
        // In the scratch memory, with a word more on the side that bits come in from.
        let at = A + 2;
        if left {
            self.write_scratch(a, count, at);
            self.write(Src::Imm(0), at - 2);
            let moves = if rest >= 8 { rest - 8 } else { rest };
            for _ in 0..moves {
                self.code.mem("asl", at, "");
                for i in 1..count as u32 {
                    self.code.mem("rol", at + 2 * i, "");
                }
            }
            self.forget();
            let back = if rest >= 8 { 1 } else { 0 };
            for i in 0..count {
                if i < whole {
                    self.place[out as usize][i] = Src::Imm(0);
                    continue;
                }
                self.lda(Src::Mem(at + 2 * (i - whole) as u32 - back));
                self.a.set(Src::A);
                self.result(out, i);
            }
            return;
        }
        let have = (whole + count + 1).min(width);
        self.write_scratch(a, have, at);
        if have <= whole + count {
            // What comes in from above the value.
            if signed {
                self.lda(Src::Mem(at + 2 * have as u32 - 2));
                self.code.op("asl");
                self.code.imm("lda", 0);
                self.code.imm("sbc", 0);
                self.with("eor", Src::Imm(0xFFFF));
            }
            for i in have..=whole + count {
                let to = at + 2 * i as u32;
                if signed {
                    self.sta(to);
                } else {
                    self.write(Src::Imm(0), to);
                }
            }
        }
        let moves = if rest >= 8 { rest - 8 } else { rest };
        // One more word than the result has, whose low bits move into it.
        let top = whole + count;
        let first = whole;
        for _ in 0..moves {
            self.code.mem("lsr", at + 2 * top as u32, "");
            for i in (first..top).rev() {
                self.code.mem("ror", at + 2 * i as u32, "");
            }
        }
        self.forget();
        let ahead = if rest >= 8 { 1 } else { 0 };
        for i in 0..count {
            self.lda(Src::Mem(at + 2 * (i + whole) as u32 + ahead));
            self.a.set(Src::A);
            self.result(out, i);
        }
    }

    pub(super) fn write_scratch(&mut self, v: Val, count: usize, at: u32) {
        let to: Vec<u32> = (0..count as u32).map(|i| at + 2 * i).collect();
        self.write_all(&self.sources(v, count), &to);
    }

    /// Shifts the accumulator by less than 16.
    pub(super) fn shift_word(&mut self, left: bool, count: usize) {
        let (step, mask) = if left {
            ("asl", 0xFF00)
        } else {
            ("lsr", 0x00FF)
        };
        let mut count = count;
        if count >= 8 {
            self.code.op("xba");
            self.with("and", Src::Imm(mask));
            count -= 8;
        }
        for _ in 0..count {
            self.op(step);
        }
        self.a.set(Src::A);
    }
}
