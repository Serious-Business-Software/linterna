//! Turns the operators of a Wasm function, which work on a stack, into instructions that name their operands.

use crate::wasm_ir::{BinOp, FuncSig, Inst, Trap, UnOp, Val, ValWidth, Var};
use anyhow::{Result, bail, ensure};
use wasmparser::{BlockType, MemArg, Operator};

struct Frame {
    /// The height of the stack where the block starts.
    height: usize,
    result: Option<Var>,
    is_loop: bool,
}

pub(crate) struct Lower<'a> {
    pub sigs: &'a [FuncSig],
    pub func_sigs: &'a [u32],
    pub returns: bool,
    pub vars: Vec<ValWidth>,
    pub insts: Vec<Inst>,
    pub values: u32,
    stack: Vec<Val>,
    frames: Vec<Frame>,
    /// How many blocks have started in code that is never reached, plus one, or 0 in code that is.
    dead: u32,
}

impl<'a> Lower<'a> {
    pub fn new(
        sigs: &'a [FuncSig],
        func_sigs: &'a [u32],
        returns: bool,
        vars: Vec<ValWidth>,
    ) -> Lower<'a> {
        let mut lower = Lower {
            sigs,
            func_sigs,
            returns,
            vars,
            insts: Vec::new(),
            values: 0,
            stack: Vec::new(),
            frames: Vec::new(),
            dead: 0,
        };
        if !returns {
            // A branch may leave the function, and then it goes to the end of this block.
            lower.insts.push(Inst::Block);
            lower.frames.push(Frame {
                height: 0,
                result: None,
                is_loop: false,
            });
        }
        lower
    }

    fn pop(&mut self) -> Result<Val> {
        let value = self.stack.pop();
        value.ok_or_else(|| anyhow::anyhow!("a Wasm operator finds its stack empty"))
    }

    /// A new value, on the stack.
    fn push(&mut self) -> Val {
        self.values += 1;
        self.stack.push(self.values - 1);
        self.values - 1
    }

    fn bin(&mut self, op: BinOp, wide: bool) -> Result<()> {
        let (b, a) = (self.pop()?, self.pop()?);
        let out = self.push();
        self.insts.push(Inst::Bin {
            out,
            op,
            wide,
            a,
            b,
        });
        Ok(())
    }

    fn un(&mut self, op: UnOp, wide: bool) -> Result<()> {
        let a = self.pop()?;
        let out = self.push();
        self.insts.push(Inst::Un { out, op, wide, a });
        Ok(())
    }

    fn constant(&mut self, value: u64) {
        let out = self.push();
        self.insts.push(Inst::Const { out, value });
    }

    fn load(&mut self, memarg: MemArg, bytes: u8, signed: bool, wide: bool) -> Result<()> {
        let (offset, aligned) = place(memarg, bytes)?;
        let addr = self.pop()?;
        let out = self.push();
        self.insts.push(Inst::Load {
            out,
            bytes,
            signed,
            wide,
            addr,
            offset,
            aligned,
        });
        Ok(())
    }

    fn store(&mut self, memarg: MemArg, bytes: u8) -> Result<()> {
        let (offset, aligned) = place(memarg, bytes)?;
        let (val, addr) = (self.pop()?, self.pop()?);
        self.insts.push(Inst::Store {
            bytes,
            addr,
            val,
            offset,
            aligned,
        });
        Ok(())
    }

    fn block(&mut self, blockty: BlockType, is_loop: bool) -> Result<()> {
        let width = match blockty {
            BlockType::Empty => None,
            BlockType::Type(ty) => Some(ValWidth::of(ty)?),
            BlockType::FuncType(_) => bail!("blocks with several values are not supported"),
        };
        let result = width.map(|w| {
            self.vars.push(w);
            self.vars.len() as Var - 1
        });
        self.frames.push(Frame {
            height: self.stack.len(),
            result,
            is_loop,
        });
        Ok(())
    }

    /// Stores the top of the stack as the result of the block `depth` outwards, for a branch to its end, and returns
    /// the branch.
    fn branch(&mut self, depth: u32, keep: bool) -> Result<Inst> {
        let Some(at) = self.frames.len().checked_sub(1 + depth as usize) else {
            let val = if self.returns {
                Some(self.pop()?)
            } else {
                None
            };
            self.stack.extend(val.filter(|_| keep));
            return Ok(Inst::Return { val });
        };
        if let Some(var) = self.frames[at].result.filter(|_| !self.frames[at].is_loop) {
            let val = self.pop()?;
            self.insts.push(Inst::Set { var, val });
            self.stack.extend(Some(val).filter(|_| keep));
        }
        Ok(Inst::Br { depth })
    }

    /// The end of the code of a block, or of the first half of an `if`.
    fn leave(&mut self, inst: Inst) -> Result<()> {
        let frame = self.frames.last();
        let (height, result) = frame.map_or((0, None), |f| (f.height, f.result));
        if self.dead == 0
            && let Some(var) = result
        {
            let val = self.pop()?;
            self.insts.push(Inst::Set { var, val });
        }
        self.dead = 0;
        self.stack.truncate(height);
        self.insts.push(inst);
        Ok(())
    }

    fn call(&mut self, sig: u32) -> Result<(Vec<Val>, bool)> {
        let sig = self.sigs.get(sig as usize);
        let sig = sig.ok_or_else(|| anyhow::anyhow!("a call of an unknown type"))?;
        let args = self.stack.len().checked_sub(sig.params.len());
        let args = args.ok_or_else(|| anyhow::anyhow!("a call without its arguments"))?;
        Ok((self.stack.split_off(args), !sig.results.is_empty()))
    }

    pub fn operator(&mut self, op: Operator<'_>) -> Result<()> {
        use Operator as O;
        if self.dead > 0 {
            match op {
                O::Block { .. } | O::Loop { .. } | O::If { .. } => self.dead += 1,
                O::End if self.dead > 1 => self.dead -= 1,
                // The block that the code stopped in ends, and what follows can be reached.
                O::End | O::Else if self.dead == 1 => return self.end_or_else(&op),
                _ => {}
            }
            return Ok(());
        }
        match op {
            O::Nop => {}
            O::Block { blockty } => {
                self.block(blockty, false)?;
                self.insts.push(Inst::Block);
            }
            O::Loop { blockty } => {
                self.block(blockty, true)?;
                self.insts.push(Inst::Loop);
            }
            O::If { blockty } => {
                let cond = self.pop()?;
                self.block(blockty, false)?;
                self.insts.push(Inst::If { cond });
            }
            O::Else | O::End => self.end_or_else(&op)?,
            O::Br { relative_depth } => {
                let branch = self.branch(relative_depth, false)?;
                self.stop(branch);
            }
            O::BrIf { relative_depth } => {
                let cond = self.pop()?;
                match self.branch(relative_depth, true)? {
                    Inst::Br { depth } => self.insts.push(Inst::BrIf { cond, depth }),
                    leave => self.insts.extend([Inst::If { cond }, leave, Inst::End]),
                }
            }
            O::BrTable { targets } => self.switch(&targets)?,
            O::Return => {
                let val = if self.returns {
                    Some(self.pop()?)
                } else {
                    None
                };
                self.stop(Inst::Return { val });
            }
            O::Call {
                function_index: func,
            } => {
                let sig = self.func_sigs.get(func as usize);
                let sig = sig.ok_or_else(|| anyhow::anyhow!("a call of function {func}"))?;
                let (args, returns) = self.call(*sig)?;
                let out = returns.then(|| self.push());
                self.insts.push(Inst::Call { out, func, args });
            }
            O::CallIndirect { type_index, .. } => {
                let index = self.pop()?;
                let (args, returns) = self.call(type_index)?;
                let out = returns.then(|| self.push());
                self.insts.push(Inst::CallIndirect {
                    out,
                    sig: type_index,
                    index,
                    args,
                });
            }
            O::Drop => {
                self.pop()?;
            }
            O::Select | O::TypedSelect { .. } => {
                let (cond, b, a) = (self.pop()?, self.pop()?, self.pop()?);
                let out = self.push();
                self.insts.push(Inst::Select { out, a, b, cond });
            }
            O::LocalGet { local_index: var } => {
                let out = self.push();
                self.insts.push(Inst::Get { out, var });
            }
            O::LocalSet { local_index: var } => {
                let val = self.pop()?;
                self.insts.push(Inst::Set { var, val });
            }
            O::LocalTee { local_index: var } => {
                let val = self.pop()?;
                self.insts.push(Inst::Set { var, val });
                let out = self.push();
                self.insts.push(Inst::Get { out, var });
            }
            O::GlobalGet {
                global_index: global,
            } => {
                let out = self.push();
                self.insts.push(Inst::GlobalGet { out, global });
            }
            O::GlobalSet {
                global_index: global,
            } => {
                let val = self.pop()?;
                self.insts.push(Inst::GlobalSet { global, val });
            }
            O::MemorySize { .. } => {
                let out = self.push();
                self.insts.push(Inst::MemorySize { out });
            }
            O::MemoryGrow { .. } => {
                let pages = self.pop()?;
                let out = self.push();
                self.insts.push(Inst::MemoryGrow { out, pages });
            }
            O::MemoryCopy { .. } => {
                let (len, from, to) = (self.pop()?, self.pop()?, self.pop()?);
                self.insts.push(Inst::Copy { to, from, len });
            }
            O::MemoryFill { .. } => {
                let (len, byte, to) = (self.pop()?, self.pop()?, self.pop()?);
                self.insts.push(Inst::Fill { to, byte, len });
            }
            O::Unreachable => self.stop(Inst::Trap(Trap::Unreachable)),
            other => self.value_operator(other)?,
        }
        Ok(())
    }

    fn end_or_else(&mut self, op: &Operator<'_>) -> Result<()> {
        if matches!(op, Operator::Else) {
            return self.leave(Inst::Else);
        }
        if self.frames.is_empty() {
            if self.dead == 0 {
                let val = Some(self.pop()?);
                self.insts.push(Inst::Return { val });
            }
            self.dead = 0;
            return Ok(());
        }
        self.leave(Inst::End)?;
        if let Some(var) = self.frames.pop().and_then(|f| f.result) {
            let out = self.push();
            self.insts.push(Inst::Get { out, var });
        }
        if self.frames.is_empty() && !self.returns {
            self.insts.push(Inst::Return { val: None });
        }
        Ok(())
    }

    /// Adds `inst`, after which the code of the block is never reached.
    fn stop(&mut self, inst: Inst) {
        self.insts.push(inst);
        self.dead = 1;
    }

    fn switch(&mut self, targets: &wasmparser::BrTable<'_>) -> Result<()> {
        let index = self.pop()?;
        let depths = targets.targets().collect::<Result<Vec<u32>, _>>()?;
        let default = targets.default();
        for depth in depths.iter().chain([&default]) {
            let frame = self.frames.len().checked_sub(1 + *depth as usize);
            let frame = frame.map(|at| &self.frames[at]);
            ensure!(
                frame.is_some_and(|f| f.result.is_none() || f.is_loop),
                "br_table that gives a value or leaves the function is not supported"
            );
        }
        self.stop(Inst::BrTable {
            index,
            depths,
            default,
        });
        Ok(())
    }

    fn value_operator(&mut self, op: Operator<'_>) -> Result<()> {
        use Operator as O;
        if let Some((op, wide)) = bin_op(&op) {
            return self.bin(op, wide);
        }
        match op {
            O::I32Load { memarg } | O::F32Load { memarg } => self.load(memarg, 4, false, false),
            O::I64Load { memarg } | O::F64Load { memarg } => self.load(memarg, 8, false, true),
            O::I32Load8S { memarg } => self.load(memarg, 1, true, false),
            O::I32Load8U { memarg } => self.load(memarg, 1, false, false),
            O::I32Load16S { memarg } => self.load(memarg, 2, true, false),
            O::I32Load16U { memarg } => self.load(memarg, 2, false, false),
            O::I64Load8S { memarg } => self.load(memarg, 1, true, true),
            O::I64Load8U { memarg } => self.load(memarg, 1, false, true),
            O::I64Load16S { memarg } => self.load(memarg, 2, true, true),
            O::I64Load16U { memarg } => self.load(memarg, 2, false, true),
            O::I64Load32S { memarg } => self.load(memarg, 4, true, true),
            O::I64Load32U { memarg } => self.load(memarg, 4, false, true),
            O::I32Store { memarg } | O::F32Store { memarg } => self.store(memarg, 4),
            O::I64Store { memarg } | O::F64Store { memarg } => self.store(memarg, 8),
            O::I32Store8 { memarg } | O::I64Store8 { memarg } => self.store(memarg, 1),
            O::I32Store16 { memarg } | O::I64Store16 { memarg } => self.store(memarg, 2),
            O::I64Store32 { memarg } => self.store(memarg, 4),
            O::I32Const { value } => {
                self.constant(u64::from(value as u32));
                Ok(())
            }
            O::I64Const { value } => {
                self.constant(value as u64);
                Ok(())
            }
            O::F32Const { value } => {
                self.constant(u64::from(value.bits()));
                Ok(())
            }
            O::F64Const { value } => {
                self.constant(value.bits());
                Ok(())
            }
            O::I32Eqz => self.un(UnOp::Eqz, false),
            O::I64Eqz => self.un(UnOp::Eqz, true),
            O::I32Clz => self.un(UnOp::Clz, false),
            O::I64Clz => self.un(UnOp::Clz, true),
            O::I32Ctz => self.un(UnOp::Ctz, false),
            O::I64Ctz => self.un(UnOp::Ctz, true),
            O::I32Popcnt => self.un(UnOp::Popcnt, false),
            O::I64Popcnt => self.un(UnOp::Popcnt, true),
            O::I32WrapI64 => self.un(UnOp::Wrap, true),
            O::I64ExtendI32U => self.un(UnOp::Widen, false),
            O::I64ExtendI32S | O::I64Extend32S => self.un(UnOp::Sign32, true),
            O::I32Extend8S => self.un(UnOp::Sign8, false),
            O::I64Extend8S => self.un(UnOp::Sign8, true),
            O::I32Extend16S => self.un(UnOp::Sign16, false),
            O::I64Extend16S => self.un(UnOp::Sign16, true),
            // Floats can be moved, and their sign is a bit like any other. The CPU has nothing for the rest. A program
            // that makes a float of bits, or looks at its bits, reads or writes one as text.
            O::F32Neg => self.sign_bit(BinOp::Xor, 1 << 31, false),
            O::F32Abs => self.sign_bit(BinOp::And, !0u32 as u64 >> 1, false),
            O::F64Neg => self.sign_bit(BinOp::Xor, 1 << 63, true),
            O::F64Abs => self.sign_bit(BinOp::And, !0 >> 1, true),
            other if makes_float_work(&other) => {
                self.stop(Inst::Trap(Trap::Float));
                Ok(())
            }
            other => bail!("unsupported WebAssembly instruction for 65C816 AOT: {other:?}"),
        }
    }

    fn sign_bit(&mut self, op: BinOp, bits: u64, wide: bool) -> Result<()> {
        self.constant(bits);
        self.bin(op, wide)
    }
}

/// The offset of an access of `bytes`, and whether its address is a multiple of them.
fn place(memarg: MemArg, bytes: u8) -> Result<(u32, bool)> {
    let offset = u32::try_from(memarg.offset)?;
    Ok((offset, 1 << memarg.align >= bytes))
}

/// Whether the operator calculates with floats: everything with an `F32` or `F64` in its name that is left.
fn makes_float_work(op: &Operator<'_>) -> bool {
    let name = format!("{op:?}");
    name.contains("F32") || name.contains("F64")
}

fn bin_op(op: &Operator<'_>) -> Option<(BinOp, bool)> {
    use Operator as O;
    Some(match op {
        O::I32Add => (BinOp::Add, false),
        O::I32Sub => (BinOp::Sub, false),
        O::I32Mul => (BinOp::Mul, false),
        O::I32DivS => (BinOp::DivS, false),
        O::I32DivU => (BinOp::DivU, false),
        O::I32RemS => (BinOp::RemS, false),
        O::I32RemU => (BinOp::RemU, false),
        O::I32And => (BinOp::And, false),
        O::I32Or => (BinOp::Or, false),
        O::I32Xor => (BinOp::Xor, false),
        O::I32Shl => (BinOp::Shl, false),
        O::I32ShrS => (BinOp::ShrS, false),
        O::I32ShrU => (BinOp::ShrU, false),
        O::I32Rotl => (BinOp::Rotl, false),
        O::I32Rotr => (BinOp::Rotr, false),
        O::I32Eq => (BinOp::Eq, false),
        O::I32Ne => (BinOp::Ne, false),
        O::I32LtS => (BinOp::LtS, false),
        O::I32LtU => (BinOp::LtU, false),
        O::I32GtS => (BinOp::GtS, false),
        O::I32GtU => (BinOp::GtU, false),
        O::I32LeS => (BinOp::LeS, false),
        O::I32LeU => (BinOp::LeU, false),
        O::I32GeS => (BinOp::GeS, false),
        O::I32GeU => (BinOp::GeU, false),
        O::I64Add => (BinOp::Add, true),
        O::I64Sub => (BinOp::Sub, true),
        O::I64Mul => (BinOp::Mul, true),
        O::I64DivS => (BinOp::DivS, true),
        O::I64DivU => (BinOp::DivU, true),
        O::I64RemS => (BinOp::RemS, true),
        O::I64RemU => (BinOp::RemU, true),
        O::I64And => (BinOp::And, true),
        O::I64Or => (BinOp::Or, true),
        O::I64Xor => (BinOp::Xor, true),
        O::I64Shl => (BinOp::Shl, true),
        O::I64ShrS => (BinOp::ShrS, true),
        O::I64ShrU => (BinOp::ShrU, true),
        O::I64Rotl => (BinOp::Rotl, true),
        O::I64Rotr => (BinOp::Rotr, true),
        O::I64Eq => (BinOp::Eq, true),
        O::I64Ne => (BinOp::Ne, true),
        O::I64LtS => (BinOp::LtS, true),
        O::I64LtU => (BinOp::LtU, true),
        O::I64GtS => (BinOp::GtS, true),
        O::I64GtU => (BinOp::GtU, true),
        O::I64LeS => (BinOp::LeS, true),
        O::I64LeU => (BinOp::LeU, true),
        O::I64GeS => (BinOp::GeS, true),
        O::I64GeU => (BinOp::GeU, true),
        _ => return None,
    })
}
