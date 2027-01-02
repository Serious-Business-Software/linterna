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
