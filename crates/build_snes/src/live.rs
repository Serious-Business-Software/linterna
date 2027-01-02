//! Which variables of a function are still needed after each instruction, and which functions can call themselves.

use crate::wasm_ir::{FuncIr, Inst, Var, WasmModule};
use std::collections::BTreeSet;

/// A set of variables, as bits.
pub type Vars = Vec<u64>;

pub struct Live {
    /// The variables that are read before they are written.
    pub at_start: Vec<Var>,
    /// For each instruction that calls, the variables that are needed after it.
    after_call: Vec<(usize, Vars)>,
    /// What is needed where each loop starts and after the end of each other block, by that instruction.
    needed: Vec<(usize, Vars)>,
    /// The `Set` instructions whose variable is not needed after them.
    pub useless: BTreeSet<usize>,
}

pub fn has(vars: &Vars, var: Var) -> bool {
    vars[var as usize / 64] >> (var % 64) & 1 == 1
}

fn list(vars: &Vars) -> Vec<Var> {
    let all = 0..vars.len() as Var * 64;
    all.filter(|v| has(vars, *v)).collect()
}

fn join(into: &mut Vars, from: &Vars) {
    for (a, b) in into.iter_mut().zip(from) {
        *a |= b;
    }
}

impl Live {
    pub fn after_call(&self, at: usize) -> Vec<Var> {
        let found = self.after_call.iter().find(|(i, _)| *i == at);
        found.map_or(Vec::new(), |(_, vars)| list(vars))
    }

    /// What is needed at the start of the loop, or after the end of the block, that is the instruction `at`.
    pub fn needed(&self, at: usize) -> &Vars {
        // They were found from the last one to the first.
        let found = self.needed.partition_point(|(i, _)| *i > at);
        &self.needed[found].1
    }

    pub fn of(func: &FuncIr) -> Live {
        let none: Vars = vec![0; func.vars.len().div_ceil(64)];
        // What is needed where a loop starts, by its instruction. Found by going over the code until nothing changes.
        let mut loops: Vec<Vars> = vec![none.clone(); func.insts.len()];
        loop {
            let (live, changed) = Live::pass(func, &none, &mut loops);
            if !changed {
                return live;
            }
        }
    }

    fn pass(func: &FuncIr, none: &Vars, loops: &mut [Vars]) -> (Live, bool) {
        /// A block, seen from its end: what is needed after it, or where a loop starts.
        struct Open {
            target: Vars,
            after: Vars,
            other_half: Option<Vars>,
        }
        let starts = loop_starts(func);
        let mut live = none.clone();
        let mut open: Vec<Open> = Vec::new();
        let mut found = Live {
            at_start: Vec::new(),
            after_call: Vec::new(),
            needed: Vec::new(),
            useless: BTreeSet::new(),
        };
        let mut changed = false;
        for (i, inst) in func.insts.iter().enumerate().rev() {
            let target = |depth: &u32| {
                let at = open.len().checked_sub(1 + *depth as usize);
                at.map_or(none, |at| &open[at].target)
            };
            match inst {
                Inst::End => {
                    found.needed.push((i, live.clone()));
                    let target = starts[i].map_or(live.clone(), |start| loops[start].clone());
                    open.push(Open {
                        target,
                        after: live.clone(),
                        other_half: None,
                    });
                }
                Inst::Else => {
                    if let Some(block) = open.last_mut() {
                        let after = block.after.clone();
                        block.other_half = Some(std::mem::replace(&mut live, after));
                    }
                }
                Inst::If { .. } => {
                    if let Some(block) = open.pop() {
                        join(&mut live, &block.other_half.unwrap_or(block.after));
                    }
                }
                Inst::Block => {
                    open.pop();
                }
                Inst::Loop => {
                    open.pop();
                    changed |= loops[i] != live;
                    loops[i].clone_from(&live);
                    found.needed.push((i, live.clone()));
                }
                Inst::Br { depth } => live = target(depth).clone(),
                Inst::BrIf { depth, .. } => join(&mut live, target(depth)),
                Inst::BrTable {
                    depths, default, ..
                } => {
                    live = target(default).clone();
                    for depth in depths {
                        join(&mut live, target(depth));
                    }
                }
                Inst::Return { .. } | Inst::Trap(_) => live = none.clone(),
                Inst::Call { .. } | Inst::CallIndirect { .. } => {
                    found.after_call.push((i, live.clone()));
                }
                Inst::Get { var, .. } => live[*var as usize / 64] |= 1 << (var % 64),
                Inst::Set { var, .. } => {
                    let word = &mut live[*var as usize / 64];
                    if *word >> (var % 64) & 1 == 0 {
                        found.useless.insert(i);
                    }
                    *word &= !(1 << (var % 64));
                }
                _ => {}
            }
        }
        found.at_start = list(&live);
        (found, changed)
    }
}

/// For the `End` of each loop, the instruction that starts it.
fn loop_starts(func: &FuncIr) -> Vec<Option<usize>> {
    let mut starts = vec![None; func.insts.len()];
    let mut open = Vec::new();
    for (i, inst) in func.insts.iter().enumerate() {
        match inst {
            Inst::Loop => open.push(Some(i)),
            Inst::Block | Inst::If { .. } => open.push(None),
            Inst::End => starts[i] = open.pop().flatten(),
            _ => {}
        }
    }
    starts
}

/// The functions that `inst` can call.
pub fn callees(module: &WasmModule, inst: &Inst) -> Vec<u32> {
    match inst {
        Inst::Call { func, .. } => vec![*func],
        Inst::CallIndirect { sig, .. } => {
            let wanted = &module.sigs[*sig as usize];
            let all = module.table.iter().flatten().copied();
            let same = |f: &u32| module.sigs[module.funcs[*f as usize].sig_idx as usize] == *wanted;
            all.filter(same).collect()
        }
        _ => Vec::new(),
    }
}

/// The functions in groups that can call each other, so that every function is in or after the group of each that it
/// calls. A group of one calls itself only when it is in `1`.
pub fn call_groups(module: &WasmModule) -> Vec<(Vec<u32>, bool)> {
    let count = module.funcs.len();
    let edges: Vec<BTreeSet<u32>> = module
        .funcs
        .iter()
        .map(|f| f.insts.iter().flat_map(|i| callees(module, i)).collect())
        .collect();
    // Tarjan's algorithm, with its own stack.
    let mut order = vec![usize::MAX; count];
    let mut low = vec![0; count];
    let mut waiting: Vec<u32> = Vec::new();
    let mut is_waiting = vec![false; count];
    let mut groups = Vec::new();
    let mut next = 0;
    for root in 0..count {
        if order[root] != usize::MAX {
            continue;
        }
        let mut path: Vec<(usize, Vec<u32>)> = Vec::new();
        let mut enter = Some(root);
        loop {
            if let Some(f) = enter.take() {
                (order[f], low[f]) = (next, next);
                next += 1;
                waiting.push(f as u32);
                is_waiting[f] = true;
                path.push((f, edges[f].iter().copied().collect()));
            }
            let Some((f, rest)) = path.last_mut() else {
                break;
            };
            let f = *f;
            if let Some(to) = rest.pop() {
                let to = to as usize;
                if order[to] == usize::MAX {
                    enter = Some(to);
                } else if is_waiting[to] {
                    low[f] = low[f].min(order[to]);
                }
                continue;
            }
            path.pop();
            if let Some((caller, _)) = path.last() {
                low[*caller] = low[*caller].min(low[f]);
            }
            if low[f] == order[f] {
                let at = waiting.iter().position(|w| *w as usize == f).unwrap_or(0);
                let group = waiting.split_off(at);
                for member in &group {
                    is_waiting[*member as usize] = false;
                }
                let recursive = group.len() > 1 || edges[f].contains(&(f as u32));
                groups.push((group, recursive));
            }
        }
    }
    groups
}
