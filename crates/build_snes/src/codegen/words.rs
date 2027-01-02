//! What the registers hold, where the words of values are, and how code reaches them.

use super::*;

impl Gen<'_> {
    pub(super) fn forget(&mut self) {
        (self.a, self.x, self.y) = Default::default();
        self.flags = false;
        self.pointers = [None; 2];
    }

    pub(super) fn here(&mut self, label: Label) {
        self.code.here(label);
        self.forget();
    }

    pub(super) fn jump(&mut self, op: u8, label: Label) {
        self.code.ins.push(Ins::Branch(op, label));
    }

    /// A word of the frame for a temporary value, kept until value `v` is used.
    pub(super) fn slot(&mut self, v: Val) -> u32 {
        let slot = self.free.pop_first().unwrap_or_else(|| {
            let frame = &mut self.frames.funcs[self.index];
            frame.end += 2;
            frame.end - 2
        });
        self.taken.push((self.plan.until[v as usize], slot));
        slot
    }

    /// The place of word `i` in the variable that gets value `v`, which can have fewer words than the value.
    pub(super) fn place_in_target(&self, v: Val, i: usize) -> Option<u32> {
        let var = self.plan.target[v as usize]?;
        let count = self.frames.funcs[self.index].vars[var as usize].1;
        (i < count).then(|| self.var(var, i))
    }

    /// Where word `i` of a new value `v` goes.
    pub(super) fn home(&mut self, v: Val, i: usize) -> u32 {
        self.place_in_target(v, i).unwrap_or_else(|| self.slot(v))
    }

    /// Puts the word that is only in the accumulator into memory. Leaves the flags alone.
    pub(super) fn spill(&mut self) {
        if let Some((v, i)) = self.waiting.take() {
            let home = self.home(v, i);
            self.sta(home);
            self.place[v as usize][i] = Src::Mem(home);
        }
    }

    /// Takes note that the accumulator holds word `i` of `v`.
    pub(super) fn result(&mut self, v: Val, i: usize) {
        self.place[v as usize][i] = Src::A;
        self.waiting = Some((v, i));
        if self.plan.shared[v as usize] {
            self.spill();
        }
    }

    /// Notes that the memory at `at` changes.
    pub(super) fn wrote(&mut self, at: u32) {
        for reg in [&mut self.a, &mut self.x, &mut self.y] {
            reg.places.retain(|p| *p != at);
        }
        for pointer in &mut self.pointers {
            if pointer.is_some_and(|p| p.contains(&Src::Mem(at))) {
                *pointer = None;
            }
        }
    }

    pub(super) fn sta(&mut self, at: u32) {
        if self.a.places.contains(&at) {
            return;
        }
        self.code.mem("sta", at, "");
        self.wrote(at);
        self.a.places.push(at);
    }

    /// Loads the accumulator to change it or to store it: whatever else was only there goes to memory.
    pub(super) fn lda(&mut self, src: Src) {
        if src == Src::A {
            self.waiting = None;
            return;
        }
        self.spill();
        if self.a.holds(src) {
            return;
        }
        match src {
            Src::Imm(n) => self.code.imm("lda", n),
            Src::Mem(m) => self.code.mem("lda", m, ""),
            Src::Prog(addr, offset) => {
                let way = self.way(addr, offset, false);
                self.reach("lda", way, 0);
            }
            Src::A => {}
        }
        self.a.set(src);
        self.flags = true;
    }

    /// An instruction that changes the accumulator.
    pub(super) fn op(&mut self, op: &str) {
        self.code.op(op);
        self.changed();
    }

    pub(super) fn changed(&mut self) {
        self.a.set(Src::A);
        self.flags = true;
    }

    pub(super) fn with(&mut self, op: &str, src: Src) {
        match src {
            Src::Imm(n) => self.code.imm(op, n),
            Src::Mem(m) => self.code.mem(op, m, ""),
            Src::Prog(addr, offset) => {
                let way = self.way(addr, offset, false);
                self.reach(op, way, 0);
            }
            Src::A => unreachable!("an operand in the accumulator"),
        }
        if op == "cmp" {
            self.flags = false;
        } else {
            self.changed();
        }
    }

    pub(super) fn write(&mut self, src: Src, at: u32) {
        if src == Src::Mem(at) {
            return;
        }
        if src == Src::Imm(0) {
            self.code.mem("stz", at, "");
            self.wrote(at);
            return;
        }
        self.lda(src);
        self.sta(at);
    }

    /// Writes words that may be where others of them go.
    pub(super) fn write_all(&mut self, src: &[Src], to: &[u32]) {
        let mut src = src.to_vec();
        let first = src.iter().position(|s| *s == Src::A);
        if let Some(i) = first {
            if src.iter().any(|s| self.reads(*s, to[i])) {
                src[i] = self.settle();
            } else {
                self.write(Src::A, to[i]);
                src[i] = Src::Mem(to[i]);
            }
        }
        let clash = |i: usize, later: &[Src]| later.iter().any(|s| self.reads(*s, to[i]));
        if !(0..to.len()).any(|i| clash(i, &src[i + 1..])) {
            for (src, to) in src.iter().zip(to) {
                self.write(*src, *to);
            }
        } else if !(0..to.len()).any(|i| clash(i, &src[..i])) {
            for (src, to) in src.iter().zip(to).rev() {
                self.write(*src, *to);
            }
        } else {
            self.push_all(&src, to);
        }
    }

    /// Whether getting `src` needs the word of the frame at `at`.
    pub(super) fn reads(&self, src: Src, at: u32) -> bool {
        match src {
            Src::Prog(addr, _) => (0..2).any(|i| self.reads(self.src(addr, i), at)),
            _ => src == Src::Mem(at),
        }
    }

    /// The words of a result go into the variable that gets it one by one. When a later word still needs what is there,
    /// such as the address of a number that replaces its address, the result goes elsewhere first.
    pub(super) fn keep_operands(&mut self, out: Val, operands: &[Val]) {
        let count = self.words(out);
        let clash = |v: Val| {
            (0..self.words(v)).any(|j| {
                let src = self.src(v, j);
                let all = matches!(src, Src::Prog(..));
                (0..count)
                    .filter(|i| all || *i < j)
                    .filter_map(|i| self.place_in_target(out, i))
                    .any(|at| self.reads(src, at))
            })
        };
        if count > 1 && operands.iter().any(|v| clash(*v)) {
            self.plan.target[out as usize] = None;
        }
    }

    /// Stores the word that is only in the accumulator and returns where it is then.
    pub(super) fn settle(&mut self) -> Src {
        let (v, i) = self.waiting.unwrap_or_default();
        self.spill();
        self.place[v as usize][i]
    }

    pub(super) fn sources(&self, v: Val, count: usize) -> Vec<Src> {
        (0..count).map(|i| self.src(v, i)).collect()
    }

    /// Puts word `src` into an index register and returns its name.
    pub(super) fn indexed(&mut self, src: Src, only_x: bool) -> &'static str {
        if src != Src::A {
            if self.x.holds(src) {
                self.last_x = true;
                return "x";
            }
            if self.y.holds(src) && !only_x {
                self.last_x = false;
                return "y";
            }
        }
        let into_x = only_x || !self.last_x;
        self.index(src, into_x);
        self.last_x = into_x;
        if into_x { "x" } else { "y" }
    }

    /// Puts word `src` into X, or Y. Changes the other one if `src` is in the program's memory.
    pub(super) fn index(&mut self, src: Src, into_x: bool) {
        let (load, copy) = if into_x {
            ("ldx", "tax")
        } else {
            ("ldy", "tay")
        };
        let known = if src == Src::A {
            self.waiting = None;
            true
        } else {
            self.a.holds(src)
        };
        if known {
            self.code.op(copy);
            let same = self.a.clone();
            *(if into_x { &mut self.x } else { &mut self.y }) = same;
            self.flags = true;
            return;
        }
        match src {
            Src::Imm(n) => self.code.imm(load, n),
            Src::Mem(m) => self.code.mem(load, m, ""),
            Src::Prog(addr, offset) => match self.src(addr, 0) {
                Src::Imm(c) => self.code.mem(load, NEAR + u32::from(c) + offset, ""),
                at => {
                    if !(if into_x { &self.y } else { &self.x }).holds(at) {
                        self.index(at, !into_x);
                    }
                    self.code
                        .mem(load, NEAR + offset, if into_x { "y" } else { "x" });
                }
            },
            Src::A => {}
        }
        (if into_x { &mut self.x } else { &mut self.y }).set(src);
        self.flags = false;
    }

    /// How to reach `len` bytes of the program's memory at `addr + offset`.
    pub(super) fn way(&mut self, addr: Val, offset: u32, only_x: bool) -> Way {
        if let Some(c) = self.facts.constants[addr as usize] {
            let at = NEAR + c as u32 + offset;
            return Way::Near(if at > 0xFFF8 { 0x7E_0000 + at } else { at }, "");
        }
        if self.program.facts.small || self.facts.max[addr as usize] <= 0xFFFF {
            let at = NEAR + offset;
            let far = at > 0xFFF8;
            let index = self.indexed(self.src(addr, 0), only_x || far);
            return Way::Near(if far { 0x7E_0000 + at } else { at }, index);
        }
        let words = [self.src(addr, 0), self.src(addr, 1)];
        if let Some(i) = self.pointers.iter().position(|p| *p == Some(words)) {
            self.last_pointer = i;
            return Way::Far(POINTERS[i], offset);
        }
        let i = 1 - self.last_pointer;
        self.last_pointer = i;
        if words[1] == Src::A {
            self.spill();
        }
        let words = [self.src(addr, 0), self.src(addr, 1)];
        self.lda(words[0]);
        self.code.op("clc");
        self.with("adc", Src::Imm(MEMORY as u16));
        self.sta(POINTERS[i]);
        self.lda(words[1]);
        self.with("adc", Src::Imm((MEMORY >> 16) as u16));
        self.sta(POINTERS[i] + 2);
        self.a.set(Src::A);
        self.pointers[i] = (!words.contains(&Src::A)).then_some(words);
        Way::Far(POINTERS[i], offset)
    }

    /// An instruction on the program's memory, `more` bytes further on.
    pub(super) fn reach(&mut self, op: &str, way: Way, more: u32) {
        match way {
            Way::Near(at, index) => self.code.mem(op, at + more, index),
            Way::Far(pointer, offset) => {
                let offset = Src::Imm((offset + more) as u16);
                if !self.y.holds(offset) {
                    self.with_y(offset);
                }
                let opcode = if op == "lda" { 0xB7 } else { 0x97 };
                self.code.bytes(&[opcode, pointer as u8]);
            }
        }
    }

    pub(super) fn with_y(&mut self, src: Src) {
        if let Src::Imm(n) = src {
            self.code.imm("ldy", n);
        }
        self.y.set(src);
        self.flags = false;
    }

    /// Runs a part of the runtime, which leaves nothing in the registers but its result.
    pub(super) fn run(&mut self, address: u32) {
        self.spill();
        self.code.ins.push(Ins::Call(Target::Addr(address)));
        self.forget();
    }

    /// Takes the result of the runtime from its scratch memory.
    pub(super) fn fetch(&mut self, out: Val, at: u32, count: usize) {
        for i in 0..self.words(out).min(count) {
            self.lda(Src::Mem(at + 2 * i as u32));
            self.a.set(Src::A);
            self.result(out, i);
        }
    }
}
