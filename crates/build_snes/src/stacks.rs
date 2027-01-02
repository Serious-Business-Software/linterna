//! How deep the two stacks get: the one of the CPU, with return addresses, and the one that the program keeps in its
//! memory for its larger variables. What does not recurse is known now, and the rest is checked while it runs.

use crate::live::{call_groups, callees};
use crate::wasm_ir::{BinOp, FuncIr, Inst, WasmModule};
use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, HashSet};

/// What the CPU's stack has to have room for besides the calls of the game: the kernel, the runtime, and the handler
/// of an interrupt.
const SPARE: u32 = 160;

pub(crate) struct Stacks {
    /// The functions in groups that call each other, the callees first, and whether they do.
    pub order: Vec<(Vec<u32>, bool)>,
    /// For each function, the number of its group of functions that call each other, and whether they do.
    pub groups: Vec<(usize, bool)>,
    /// The bytes that each function takes of the program's stack.
    frames: Vec<u32>,
    /// How many bytes of each stack a group needs, without calls of itself.
    depths: Vec<[u32; 2]>,
}

/// The functions outside `group` that it calls.
pub(crate) fn called(module: &WasmModule, group: &[u32]) -> Vec<u32> {
    let insts = group.iter().flat_map(|f| &module.funcs[*f as usize].insts);
    let all = insts.flat_map(|i| callees(module, i));
    all.filter(|f| !group.contains(f)).collect()
}

impl Stacks {
    pub fn of(module: &WasmModule) -> Result<Stacks> {
        let groups = call_groups(module);
        let mut out = Stacks {
            groups: vec![(0, false); module.funcs.len()],
            frames: module
                .funcs
                .iter()
                .map(|f| frame(module, f))
                .collect::<Result<_>>()?,
            order: Vec::new(),
            depths: Vec::new(),
        };
        for (i, (group, again)) in groups.iter().enumerate() {
            let below = called(module, group)
                .into_iter()
                .map(|f| out.depths[out.groups[f as usize].0]);
            let below = below.fold([0, 0], |a, b| [a[0].max(b[0]), a[1].max(b[1])]);
            let frame = group
                .iter()
                .map(|f| out.frames[*f as usize])
                .max()
                .unwrap_or(0);
            // A return address has 3 bytes, and a call through the table needs two.
            out.depths.push([below[0] + 6, below[1] + frame]);
            for f in group {
                out.groups[*f as usize] = (i, *again);
            }
        }
        out.order = groups;
        Ok(out)
    }

    fn most(&self, stack: usize) -> u32 {
        self.depths.iter().map(|d| d[stack]).max().unwrap_or(0)
    }

    /// The bytes that the CPU's stack needs below any function.
    pub fn cpu(&self) -> u32 {
        self.most(0) + SPARE
    }

    /// What the program's stack pointer has to be at least when `func` starts, if that has to be checked.
    pub fn least(&self, func: u32) -> Option<u32> {
        let (group, again) = self.groups[func as usize];
        (again && self.frames[func as usize] > 0).then(|| self.depths[group][1])
    }

    /// The bytes that the program's stack needs for everything that does not recurse.
    pub fn program(&self) -> u32 {
        self.most(1)
    }

    pub fn recurses(&self) -> bool {
        self.order.iter().any(|(_, again)| *again)
    }

    /// Checks that the program's stack, which starts at `top`, is long enough for everything that does not recurse.
    pub fn check(&self, top: Option<u64>) -> Result<()> {
        let needed = self.most(1);
        ensure!(
            top.is_none_or(|top| u64::from(needed) <= top),
            "the game's functions need {needed} bytes of stack at the deepest call, and it has {}",
            top.unwrap_or(0)
        );
        Ok(())
    }
}

/// The bytes that `func` takes of the program's stack, whose pointer is global 0 if the program has one.
fn frame(module: &WasmModule, func: &FuncIr) -> Result<u32> {
    if module.stack_top().is_none() {
        return Ok(0);
    }
    let mut constants = HashMap::new();
    let mut pointers = HashSet::new();
    let mut most = 0;
    for inst in &func.insts {
        match inst {
            Inst::Const { out, value } => {
                constants.insert(*out, *value as u32);
            }
            Inst::GlobalGet { out, global: 0 } => {
                pointers.insert(*out);
            }
            Inst::Bin {
                op: BinOp::Sub,
                a,
                b,
                ..
            } if pointers.contains(a) => {
                let size = constants
                    .get(b)
                    .context("a function has a stack frame of unknown size")?;
                most = most.max(*size);
            }
            _ => {}
        }
    }
    Ok(most)
}
