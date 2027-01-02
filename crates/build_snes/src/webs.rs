//! Gives each use of a local variable a variable of its own. The compiler that made the program keeps unrelated numbers
//! in the same local when it can, and then the largest one decides how the others are kept. All variables that come from
//! one local still share its place in memory, since only one of them is needed at a time.

use crate::live::{Live, Vars, has};
use crate::wasm_ir::{FuncIr, Inst, Var, WasmModule};

/// Splits the variables of all functions of `module`.
pub(crate) fn split(module: &mut WasmModule) {
    for func in &mut module.funcs {
        let params = module.sigs[func.sig_idx as usize].params.len();
        split_one(func, params);
    }
}

/// For each local, the number of the group of writes whose value it can have.
type State = Vec<u32>;

/// Groups of writes that the same read can see.
struct Groups(Vec<u32>);

impl Groups {
    fn add(&mut self) -> u32 {
        self.0.push(self.0.len() as u32);
        self.0.len() as u32 - 1
    }

    fn first(&mut self, mut g: u32) -> u32 {
        while self.0[g as usize] != g {
            let up = self.0[self.0[g as usize] as usize];
            self.0[g as usize] = up;
            g = up;
        }
        g
    }

    /// Makes one group of two, which keeps the lower number.
    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.first(a), self.first(b));
        self.0[a.max(b) as usize] = a.min(b);
    }

    /// Brings `from` to a place where the variables in `live` are needed and that `into` comes to as well.
    fn meet(&mut self, into: &mut Option<State>, from: &State, live: &Vars) {
        let Some(into) = into else {
            *into = Some(from.clone());
            return;
        };
        for (var, (a, b)) in into.iter_mut().zip(from).enumerate() {
            if has(live, var as Var) {
                self.join(*a, *b);
            }
        }
    }
}

struct Open {
    /// What comes to the end of a block, or to the start of a loop.
    target: Option<State>,
    /// The instruction that has what is needed there.
    at: usize,
    is_loop: bool,
    /// What an `if` without an `else` goes on with.
    other: Option<State>,
}

fn split_one(func: &mut FuncIr, params: usize) {
    let live = Live::of(func);
    let ends = ends(func);
    let mut groups = Groups(Vec::new());
    // A local starts with an argument or zero, which the group with its number stands for.
    let mut state: Option<State> = Some(func.vars.iter().map(|_| groups.add()).collect());
    let mut found: Vec<Option<u32>> = vec![None; func.insts.len()];
    let mut open: Vec<Open> = Vec::new();
    for (i, inst) in func.insts.iter().enumerate() {
        match inst {
            Inst::Block | Inst::Loop | Inst::If { .. } => {
                let is_loop = *inst == Inst::Loop;
                let (at, target) = if is_loop {
                    (i, state.clone())
                } else {
                    (ends[i], None)
                };
                let other = state.clone().filter(|_| matches!(inst, Inst::If { .. }));
                open.push(Open {
                    target,
                    at,
                    is_loop,
                    other,
                });
            }
            Inst::Else => {
                if let Some(block) = open.last_mut() {
                    if let Some(state) = &state {
                        groups.meet(&mut block.target, state, live.needed(block.at));
                    }
                    state = block.other.take();
                }
            }
            Inst::End => {
                if let Some(mut block) = open.pop()
                    && !block.is_loop
                {
                    for from in [state.take(), block.other.take()].into_iter().flatten() {
                        groups.meet(&mut block.target, &from, live.needed(block.at));
                    }
                    state = block.target;
                }
            }
            Inst::Get { var, .. } => found[i] = state.as_ref().map(|s| s[*var as usize]),
            Inst::Set { var, .. } => {
                if let Some(state) = &mut state {
                    state[*var as usize] = groups.add();
                    found[i] = Some(state[*var as usize]);
                }
            }
            Inst::Br { .. } | Inst::BrIf { .. } | Inst::BrTable { .. } => {
                let depths = match inst {
                    Inst::Br { depth } | Inst::BrIf { depth, .. } => vec![*depth],
                    Inst::BrTable {
                        depths, default, ..
                    } => [&depths[..], &[*default]].concat(),
                    _ => Vec::new(),
                };
                for depth in depths {
                    let at = open.len().checked_sub(1 + depth as usize);
                    if let (Some(at), Some(state)) = (at, &state) {
                        let block = &mut open[at];
                        groups.meet(&mut block.target, state, live.needed(block.at));
                    }
                }
                if !matches!(inst, Inst::BrIf { .. }) {
                    state = None;
                }
            }
            Inst::Return { .. } | Inst::Trap(_) => state = None,
            _ => {}
        }
    }
    rename(func, params, &mut groups, &found);
}

/// Writes the program with a variable for each group. The parameters stay the first ones.
fn rename(func: &mut FuncIr, params: usize, groups: &mut Groups, found: &[Option<u32>]) {
    let mut names: Vec<Option<Var>> = vec![None; groups.0.len()];
    let mut vars = func.vars[..params].to_vec();
    let mut homes = func.homes[..params].to_vec();
    for (param, name) in names.iter_mut().enumerate().take(params) {
        *name = Some(param as Var);
    }
    for (inst, group) in func.insts.iter_mut().zip(found) {
        // Code that cannot run keeps its variable, and the name of that one is any of the same width.
        let (Inst::Get { var, .. } | Inst::Set { var, .. }) = inst else {
            continue;
        };
        let group = groups.first(group.unwrap_or(*var)) as usize;
        let name = *names[group].get_or_insert_with(|| {
            vars.push(func.vars[*var as usize]);
            homes.push(func.homes[*var as usize]);
            vars.len() as Var - 1
        });
        *var = name;
    }
    (func.vars, func.homes) = (vars, homes);
}

/// For each instruction that starts a block, the one that ends it.
fn ends(func: &FuncIr) -> Vec<usize> {
    let mut ends = vec![0; func.insts.len()];
    let mut open = Vec::new();
    for (i, inst) in func.insts.iter().enumerate() {
        match inst {
            Inst::Block | Inst::Loop | Inst::If { .. } => open.push(i),
            Inst::End => {
                if let Some(start) = open.pop() {
                    ends[start] = i;
                }
            }
            _ => {}
        }
    }
    ends
}
