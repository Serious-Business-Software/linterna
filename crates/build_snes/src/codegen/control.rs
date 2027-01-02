//! Code for blocks, jumps and calls.

use super::*;

impl Gen<'_> {
    pub(super) fn control(&mut self, inst: &Inst) {
        match *inst {
            Inst::Block => {
                self.spill();
                let end = self.code.label();
                self.blocks.push(Block {
                    end,
                    target: end,
                    other: None,
                });
            }
            Inst::Loop => {
                self.spill();
                let (end, target) = (self.code.label(), self.code.label());
                self.here(target);
                self.blocks.push(Block {
                    end,
                    target,
                    other: None,
                });
            }
            Inst::If { cond } => {
                let (end, other) = (self.code.label(), self.code.label());
                self.branch(cond, false, other);
                self.spill();
                self.blocks.push(Block {
                    end,
                    target: end,
                    other: Some(other),
                });
            }
            Inst::Else => {
                self.spill();
                if let Some((end, other)) = self
                    .blocks
                    .last_mut()
                    .and_then(|b| Some((b.end, b.other.take()?)))
                {
                    if !self.stopped() {
                        self.code.ins.push(Ins::Jump(end));
                    }
                    self.here(other);
                }
            }
            Inst::End => {
                self.spill();
                if let Some(block) = self.blocks.pop() {
                    // Nothing jumps to the end of a loop.
                    let end = (block.end == block.target).then_some(block.end);
                    for label in block.other.into_iter().chain(end) {
                        self.here(label);
                    }
                }
            }
            Inst::Br { depth } => {
                self.spill();
                let target = self.target(depth);
                self.code.ins.push(Ins::Jump(target));
            }
            Inst::BrIf { cond, depth } => {
                let target = self.target(depth);
                self.branch(cond, true, target);
            }
            Inst::BrTable {
                index,
                ref depths,
                default,
            } => self.switch(index, depths, default),
            Inst::Return { val } => {
                let count = self.frames.results[self.index];
                if let Some(val) = val.filter(|_| count > 0) {
                    let src = self.sources(val, count);
                    if src[0] == Src::A && count > 1 {
                        self.spill();
                    }
                    for i in (0..count).rev() {
                        match i {
                            0 => self.lda(self.src(val, 0)),
                            _ => self.write(self.src(val, i), RESULT + 2 * i as u32),
                        }
                    }
                }
                self.code.op("rtl");
            }
            Inst::Trap(trap) => self.code.bytes(&[0x00, trap as u8]),
            _ => {}
        }
    }

    /// Whether the code before this is never left at its end.
    pub(super) fn stopped(&self) -> bool {
        matches!(self.code.ins.last(), Some(Ins::Jump(_)))
    }

    pub(super) fn target(&self, depth: u32) -> Label {
        self.blocks[self.blocks.len() - 1 - depth as usize].target
    }

    pub(super) fn switch(&mut self, index: Val, depths: &[u32], default: u32) {
        let other = self.target(default);
        if self.words(index) > 1 || matches!(self.src(index, 1), Src::Mem(_) | Src::A) {
            self.spill();
            self.lda(self.src(index, 1));
            self.jump(BNE, other);
        }
        self.lda(self.src(index, 0));
        self.with("cmp", Src::Imm(depths.len() as u16));
        self.jump(BCS, other);
        self.op("asl");
        self.code.op("tax");
        let labels = depths.iter().map(|d| self.target(*d)).collect();
        self.code.ins.push(Ins::Switch(labels));
        self.forget();
    }

    pub(super) fn call(&mut self, out: Option<Val>, func: u32, args: &[Val]) {
        let (group, calls_itself) = self.program.stacks.groups[func as usize];
        let again = calls_itself && group == self.program.stacks.groups[self.index].0;
        let saved = if again { self.save(args) } else { Vec::new() };
        let vars = self.frames.funcs[func as usize].vars.clone();
        let (mut src, mut to) = (Vec::new(), Vec::new());
        for (arg, (at, count)) in args.iter().zip(vars) {
            src.extend(self.sources(*arg, count));
            to.extend((0..count as u32).map(|i| at + 2 * i));
        }
        if again {
            self.push_all(&src, &to);
        } else {
            self.write_all(&src, &to);
        }
        self.spill();
        self.code.ins.push(Ins::Call(Target::Func(func)));
        let count = self.frames.results[func as usize];
        self.returned(out, count, &saved);
    }

    pub(super) fn call_indirect(&mut self, out: Option<Val>, index: Val, args: &[Val]) {
        let inst = &self.program.module.funcs[self.index].insts[self.at];
        let group = self.program.stacks.groups[self.index];
        let again = |f: &u32| self.program.stacks.groups[*f as usize] == (group.0, true);
        let used = [args, &[index]].concat();
        let saved = if callees(self.program.module, inst).iter().any(again) {
            self.save(&used)
        } else {
            Vec::new()
        };
        let mut values = vec![(index, 2, B)];
        for (i, arg) in args.iter().enumerate() {
            values.push((*arg, self.words(*arg).max(1), SHARED_ARGS + 8 * i as u32));
        }
        // The words above those that the value has are zero.
        for (i, arg) in args.iter().enumerate() {
            for word in self.words(*arg).max(1)..4 {
                let at = SHARED_ARGS + 8 * i as u32 + 2 * word as u32;
                self.write(self.src(*arg, word), at);
            }
        }
        self.pass_late(&values);
        self.spill();
        let Inst::CallIndirect { sig, .. } = inst else {
            return;
        };
        let sig = &self.program.module.sigs[*sig as usize];
        // Functions of the same type have the same number, whichever type they name.
        let same = self.program.module.sigs.iter().position(|s| s == sig);
        self.code.imm("ldx", same.unwrap_or(0) as u16);
        self.code
            .ins
            .push(Ins::Call(Target::Addr(self.program.runtime.call_indirect)));
        let count = out.map_or(0, |_| {
            sig.results
                .first()
                .map_or(0, |w| usize::from(w.byte_len() / 2))
        });
        self.returned(out, count, &saved);
    }

    /// Pushes everything that is needed after a call that may come back to this function, and returns what that was.
    pub(super) fn save(&mut self, args: &[Val]) -> Vec<u32> {
        if self.waiting.is_some_and(|(v, _)| !args.contains(&v)) {
            self.spill();
        }
        let mut words = BTreeSet::new();
        for var in self.live.after_call(self.at) {
            let (at, count) = self.frames.funcs[self.index].vars[var as usize];
            words.extend((0..count as u32).map(|i| at + 2 * i));
        }
        for v in 0..self.place.len() {
            if self.plan.def[v] < self.at && self.plan.until[v] > self.at {
                words.extend(self.place[v].iter().filter_map(|s| match s {
                    Src::Mem(m) => Some(*m),
                    _ => None,
                }));
            }
        }
        self.spill();
        for at in &words {
            self.lda(Src::Mem(*at));
            self.code.op("pha");
        }
        words.into_iter().collect()
    }

    /// Like `write_all`, for places that the values may be read from.
    pub(super) fn push_all(&mut self, src: &[Src], to: &[u32]) {
        let waits = src.contains(&Src::A).then(|| self.settle());
        for src in src {
            let src = waits.filter(|_| *src == Src::A).unwrap_or(*src);
            self.lda(src);
            self.code.op("pha");
        }
        for at in to.iter().rev() {
            self.op("pla");
            self.sta(*at);
        }
    }

    pub(super) fn returned(&mut self, out: Option<Val>, count: usize, saved: &[u32]) {
        self.forget();
        if !saved.is_empty() {
            self.code.mem("sta", RESULT, "");
            for at in saved.iter().rev() {
                self.op("pla");
                self.code.mem("sta", *at, "");
            }
            self.code.mem("lda", RESULT, "");
            self.forget();
        }
        let Some(out) = out.filter(|v| self.words(*v) > 0) else {
            return;
        };
        self.place[out as usize] = [Src::Imm(0); 4];
        self.result(out, 0);
        for i in 1..self.words(out).min(count) {
            self.lda(Src::Mem(RESULT + 2 * i as u32));
            self.a.set(Src::A);
            self.result(out, i);
        }
    }
}
