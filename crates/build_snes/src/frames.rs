//! Where the variables of each function are. A function has a fixed place for them in the low 8 KiB of work RAM, which
//! the CPU reaches fastest, instead of a stack: functions that are never active together share the same bytes, and one
//! that calls itself saves its own on the hardware stack.

use crate::facts::{Facts, words};
use crate::wasm_ir::{FuncSig, WasmModule};
use anyhow::{Result, ensure};
use std::collections::BTreeMap;

/// Scratch of the runtime, in the direct page.
pub const A: u32 = 0x00;
pub const B: u32 = 0x08;
/// The words of a result after the first, which is in the accumulator.
pub const RESULT: u32 = 0x20;
/// Pointers to memory above 64 KiB.
pub const POINTERS: [u32; 2] = [0x28, 0x2C];
/// Globals, then the frames, then the hardware stack, which grows down to them from `STACK_TOP`.
const GLOBALS: u32 = 0x30;
pub const STACK_TOP: u32 = 0x1D7F;
/// Arguments of a function that is called through the table, 8 bytes each.
pub const SHARED_ARGS: u32 = 0x1D80;
const MAX_SHARED_ARGS: usize = 16;

#[derive(Clone, Debug, Default)]
pub struct Frame {
    /// The address of each variable and how many words it has.
    pub vars: Vec<(u32, usize)>,
    /// How many bytes the variables have.
    var_bytes: u32,
    /// Where temporary values go.
    pub temps: u32,
    /// The first byte after the frame.
    pub end: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Frames {
    pub globals: Vec<(u32, usize)>,
    pub funcs: Vec<Frame>,
    /// How many words the result of each function has.
    pub results: Vec<usize>,
    first: u32,
}

impl Frames {
    pub fn new(module: &WasmModule, facts: &Facts) -> Result<Frames> {
        let mut at = GLOBALS;
        let mut globals = Vec::new();
        for (max, bits) in facts.global_max.iter().zip(&facts.global_bits) {
            let count = words(*max, *bits);
            globals.push((at, count));
            at += 2 * count as u32;
        }
        for FuncSig { params, .. } in &module.sigs {
            ensure!(
                params.len() <= MAX_SHARED_ARGS,
                "a function has {} parameters, and the compiler has room for {MAX_SHARED_ARGS}",
                params.len()
            );
        }
        let results = facts.result_max.iter().zip(&facts.result_bits);
        Ok(Frames {
            globals,
            results: results.map(|(max, bits)| words(*max, *bits)).collect(),
            funcs: vec![Frame::default(); module.funcs.len()],
            first: at,
        })
    }

    /// Gives the functions of `group`, which can call each other, their places after the frames of `callees`.
    pub fn place(&mut self, module: &WasmModule, facts: &Facts, group: &[u32], callees: &[u32]) {
        let ends = callees.iter().map(|f| self.funcs[*f as usize].end);
        let mut at = ends.max().unwrap_or(0).max(self.first);
        for f in group {
            let f = *f as usize;
            let first = at;
            // The address of each place, and the most words that a variable has there.
            let mut places: BTreeMap<u32, (u32, usize)> = BTreeMap::new();
            let homes = module.funcs[f].homes.iter().zip(0..);
            let sized = homes.map(|(home, var)| (*home, facts.funcs[f].var_words(var)));
            let sized: Vec<(u32, usize)> = sized.collect();
            for (home, count) in &sized {
                let place = places.entry(*home).or_default();
                place.1 = place.1.max(*count);
            }
            for place in places.values_mut() {
                place.0 = at;
                at += 2 * place.1 as u32;
            }
            self.funcs[f].vars = sized
                .iter()
                .map(|(home, count)| (places[home].0, *count))
                .collect();
            self.funcs[f].var_bytes = at - first;
        }
        for f in group {
            let frame = &mut self.funcs[*f as usize];
            (frame.temps, frame.end) = (at, at);
        }
    }

    /// The first byte that no frame uses.
    pub fn end(&self) -> u32 {
        let ends = self.funcs.iter().map(|f| f.end);
        ends.max().unwrap_or(0).max(self.first)
    }

    /// What a function saves of its own when it may be called again, at most.
    pub fn own_bytes(&self, func: u32) -> u32 {
        let frame = &self.funcs[func as usize];
        frame.var_bytes + frame.end - frame.temps
    }
}
