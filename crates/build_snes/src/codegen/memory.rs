//! Code that moves values: loads, stores and choices between two.

use super::*;

impl Gen<'_> {
    /// Passes several values, the one in the accumulator first.
    pub(super) fn pass_late(&mut self, values: &[(Val, usize, u32)]) {
        let (mut src, mut to) = (Vec::new(), Vec::new());
        for (v, count, at) in values {
            src.extend(self.sources(*v, *count));
            to.extend((0..*count as u32).map(|i| at + 2 * i));
        }
        self.write_all(&src, &to);
    }

    pub(super) fn read(&mut self, out: Val, at: u32, count: usize) {
        for i in 0..self.words(out).min(count) {
            let src = Src::Mem(at + 2 * i as u32);
            if self.plan.folded[out as usize] {
                self.place[out as usize][i] = src;
            } else {
                self.lda(src);
                self.result(out, i);
            }
        }
    }

    pub(super) fn move_words(&mut self, out: Val, a: Val, up: i32) {
        let constant = |i: usize| match self.program.module.funcs[self.index].insts[self.at] {
            Inst::Bin {
                op: BinOp::And, b, ..
            } => match self.src(b, i) {
                Src::Imm(mask) => mask,
                _ => 0xFFFF,
            },
            _ => 0xFFFF,
        };
        let mut words = [Src::Imm(0); 4];
        for (i, word) in words.iter_mut().enumerate().take(self.words(out)) {
            let from = i as i32 - up;
            if (0..4).contains(&from) && constant(i) != 0 {
                *word = self.src(a, from as usize);
            }
        }
        self.place[out as usize] = words;
        if self.waiting.is_some_and(|(v, _)| v == a) {
            self.waiting = words.iter().position(|w| *w == Src::A).map(|i| (out, i));
            if self.plan.shared[out as usize] {
                self.spill();
            }
        }
    }

    pub(super) fn load(&mut self, out: Val, bytes: u8, signed: bool, addr: Val, offset: u32) {
        let count = self.words(out);
        if self.plan.lazy[out as usize] && self.can_wait(addr, offset) {
            for i in 0..count.min(usize::from(bytes).div_ceil(2)) {
                self.place[out as usize][i] = Src::Prog(addr, offset + 2 * i as u32);
            }
            return;
        }
        let way = self.way(addr, offset, false);
        for i in 0..count.min(usize::from(bytes).div_ceil(2)) {
            self.spill();
            self.reach("lda", way, 2 * i as u32);
            self.changed();
            if bytes == 1 && self.facts.bits[out as usize] > 8 {
                self.with("and", Src::Imm(0xFF));
                if signed {
                    self.sign_byte();
                }
            }
            self.result(out, i);
        }
        if signed {
            self.sign(out, usize::from(bytes).div_ceil(2), count);
        }
    }

    /// Whether what is at `addr + offset` can be read later with one instruction and one index register.
    pub(super) fn can_wait(&self, addr: Val, offset: u32) -> bool {
        let small = self.program.facts.small || self.facts.max[addr as usize] <= 0xFFFF;
        let base = match self.src(addr, 0) {
            Src::Imm(c) => u32::from(c),
            Src::Mem(_) => 0,
            Src::Prog(..) | Src::A => return false,
        };
        small && NEAR + base + offset < 0xFFF0
    }

    /// Makes the byte in the accumulator, with zeros above it, a signed word.
    pub(super) fn sign_byte(&mut self) {
        self.with("eor", Src::Imm(0x80));
        self.code.op("sec");
        self.with("sbc", Src::Imm(0x80));
    }

    /// Fills the words of `out` from `from` on with the sign of the word in the accumulator.
    pub(super) fn sign(&mut self, out: Val, from: usize, count: usize) {
        if from >= count {
            return;
        }
        self.spill();
        self.code.op("asl");
        self.code.imm("lda", 0);
        self.code.imm("sbc", 0);
        self.with("eor", Src::Imm(0xFFFF));
        for i in from..count {
            let home = self.home(out, i);
            self.sta(home);
            self.place[out as usize][i] = Src::Mem(home);
        }
    }

    pub(super) fn store(&mut self, bytes: u8, addr: Val, val: Val, offset: u32) {
        let count = usize::from(bytes).div_ceil(2);
        let src = self.sources(val, count);
        let far = !(self.program.facts.small || self.facts.max[addr as usize] <= 0xFFFF);
        if far && src.contains(&Src::A) {
            self.spill();
        }
        let src = self.sources(val, count);
        let zeros = !far && src.iter().all(|s| *s == Src::Imm(0)) && NEAR + offset < 0xFFF0;
        let way = self.way(addr, offset, zeros);
        let near = matches!(way, Way::Near(at, _) if at < 0x1_0000);
        if bytes == 1 {
            if zeros && near {
                self.code.asm("sep #$20");
                self.reach("stz", way, 0);
                self.code.asm("rep #$20");
                return;
            }
            self.lda(src[0]);
            if let Way::Far(..) = way {
                let offset = Src::Imm(offset as u16);
                if !self.y.holds(offset) {
                    self.with_y(offset);
                }
            }
            self.code.asm("sep #$20");
            self.reach("sta", way, 0);
            self.code.asm("rep #$20");
            return;
        }
        let first = src.iter().position(|s| *s == Src::A);
        let rest = (0..count).filter(|i| Some(*i) != first);
        for i in first.into_iter().chain(rest) {
            if src[i] == Src::Imm(0) && near && matches!(way, Way::Near(_, "" | "x")) {
                self.reach("stz", way, 2 * i as u32);
                continue;
            }
            self.lda(src[i]);
            self.reach("sta", way, 2 * i as u32);
        }
    }

    pub(super) fn select(&mut self, out: Val, a: Val, b: Val, cond: Val) {
        let count = self.words(out);
        if self.waiting.is_some_and(|(v, _)| v == a || v == b) {
            self.spill();
        }
        let (yes, no) = (self.sources(a, count), self.sources(b, count));
        let (other, end) = (self.code.label(), self.code.label());
        let target = self.plan.target[out as usize];
        if count == 1 && target.is_none() {
            self.branch(cond, true, other);
            self.spill();
            self.lda(no[0]);
            self.code.ins.push(Ins::Jump(end));
            self.here(other);
            self.lda(yes[0]);
            self.here(end);
            self.result(out, 0);
            return;
        }
        let homes: Vec<u32> = (0..count).map(|i| self.home(out, i)).collect();
        let stays = |src: &[Src]| src.iter().zip(&homes).all(|(s, h)| *s == Src::Mem(*h));
        if stays(&no) {
            self.branch(cond, false, end);
            self.spill();
            self.write_all(&yes, &homes);
        } else if stays(&yes) {
            self.branch(cond, true, end);
            self.spill();
            self.write_all(&no, &homes);
        } else {
            self.branch(cond, true, other);
            self.spill();
            self.write_all(&no, &homes);
            self.code.ins.push(Ins::Jump(end));
            self.here(other);
            self.write_all(&yes, &homes);
        }
        self.here(end);
        for (i, home) in homes.iter().enumerate() {
            self.place[out as usize][i] = Src::Mem(*home);
        }
    }
}
