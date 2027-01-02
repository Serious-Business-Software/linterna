//! Takes out of a program what cannot run: code after a call that never returns, such as one that reports a panic or
//! works with floats, and values that nothing uses.

use crate::live::callees;
use crate::wasm_ir::{FuncIr, Inst, Trap, WasmModule};

/// A block that is open.
struct Open {
    is_loop: bool,
    /// Whether something jumps to its end, or can go on there.
    reached: bool,
    is_if: bool,
}

/// Prunes all functions of `module`.
pub(crate) fn prune(module: &mut WasmModule) {
    let returns = returning(module);
    for f in 0..module.funcs.len() {
        let (insts, places) = reachable(module, &module.funcs[f], &returns).0;
        let func = &mut module.funcs[f];
        (func.insts, func.places) = (insts, places);
        while drop_unused(func) {}
    }
}

/// For each function, `None` if it can return, and otherwise why it stops.
fn returning(module: &WasmModule) -> Vec<Option<Trap>> {
    let first = |f: &FuncIr| {
        let traps = f.insts.iter().filter_map(|i| match i {
            Inst::Trap(trap) => Some(*trap),
            _ => None,
        });
        traps
            .min_by_key(|trap| *trap != Trap::Float)
            .unwrap_or(Trap::Unreachable)
    };
    let mut out: Vec<Option<Trap>> = module.funcs.iter().map(|f| Some(first(f))).collect();
    loop {
        let mut changed = false;
        for (f, func) in module.funcs.iter().enumerate() {
            if out[f].is_some() && reachable(module, func, &out).1 {
                out[f] = None;
                changed = true;
            }
        }
        if !changed {
            return out;
        }
    }
}

type Code = (Vec<Inst>, Vec<u32>);

/// The code of `func` that can run, and whether it can return, when `stops` has the functions that do not.
fn reachable(module: &WasmModule, func: &FuncIr, stops: &[Option<Trap>]) -> (Code, bool) {
    let (mut insts, mut places) = (Vec::new(), Vec::new());
    let mut returns = false;
    let mut open: Vec<Open> = Vec::new();
    let mut live = true;
    // Blocks that started in code that does not run.
    let mut skipped = 0i32;
    let reach = |open: &mut Vec<Open>, depth: u32| {
        let at = open.len() - 1 - depth as usize;
        open[at].reached |= !open[at].is_loop;
    };
    for (inst, place) in func.insts.iter().zip(&func.places) {
        let mut inst = inst.clone();
        if !live {
            let opens = matches!(inst, Inst::Block | Inst::Loop | Inst::If { .. });
            let ends = inst == Inst::End;
            if opens || skipped > 0 || !(ends || inst == Inst::Else) {
                skipped += i32::from(opens) - i32::from(ends);
                continue;
            }
        }
        match &inst {
            Inst::Block | Inst::Loop | Inst::If { .. } => open.push(Open {
                is_loop: inst == Inst::Loop,
                reached: false,
                is_if: matches!(inst, Inst::If { .. }),
            }),
            Inst::Else => {
                if let Some(block) = open.last_mut() {
                    block.reached |= live;
                    block.is_if = false;
                }
                live = true;
            }
            Inst::End => {
                // Without an `else`, a condition that is not met goes on here.
                live |= open.pop().is_some_and(|b| b.reached || b.is_if);
            }
            Inst::BrIf { depth, .. } => reach(&mut open, *depth),
            Inst::Br { depth } => {
                reach(&mut open, *depth);
                live = false;
            }
            Inst::BrTable {
                depths, default, ..
            } => {
                for depth in depths.iter().chain([default]) {
                    reach(&mut open, *depth);
                }
                live = false;
            }
            Inst::Return { .. } => (returns, live) = (true, false),
            Inst::Trap(_) => live = false,
            Inst::Call { .. } | Inst::CallIndirect { .. } => {
                let all = callees(module, &inst);
                let why = all.first().and_then(|f| stops[*f as usize]);
                if let Some(why) = why
                    && all.iter().all(|f| stops[*f as usize].is_some())
                {
                    inst = Inst::Trap(why);
                    live = false;
                }
            }
            _ => {}
        }
        if matches!(inst, Inst::Trap(_)) {
            // Nobody sees what it does right before it stops.
            while insts.last().is_some_and(is_quiet) {
                insts.pop();
                places.pop();
            }
        }
        insts.push(inst);
        places.push(*place);
    }
    ((insts, places), returns)
}

/// Whether `inst` only changes what the program itself can see.
fn is_quiet(inst: &Inst) -> bool {
    use Inst::*;
    let writes = matches!(
        inst,
        Set { .. } | GlobalSet { .. } | Store { .. } | Copy { .. } | Fill { .. }
    );
    writes || inst.pure()
}

/// Takes out the values and variables that nothing reads. True if there were any.
fn drop_unused(func: &mut FuncIr) -> bool {
    let mut used = vec![false; func.values as usize];
    let mut read = vec![false; func.vars.len()];
    for inst in &func.insts {
        for value in inst.uses() {
            used[value as usize] = true;
        }
        if let Inst::Get { var, .. } = inst {
            read[*var as usize] = true;
        }
    }
    let before = func.insts.len();
    let keep: Vec<bool> = func
        .insts
        .iter()
        .map(|inst| match inst {
            Inst::Set { var, .. } => read[*var as usize],
            _ => !inst.pure() || inst.out().is_none_or(|out| used[out as usize]),
        })
        .collect();
    let mut kept = keep.iter();
    func.insts.retain(|_| kept.next() == Some(&true));
    let mut kept = keep.iter();
    func.places.retain(|_| kept.next() == Some(&true));
    func.insts.len() < before
}
