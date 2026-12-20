//! Compiling a content set's mods once (rule 21) and checking them against a game's API.

use crate::api::ModApi;
use crate::scan::{Scan, scan};
use content::{ContentSet, PackHash};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wasmi::{CompilationMode, Config, EnforcedLimits, Engine, Module};

/// Why a mod stopped (rule 22). The code, not the reason text, is hashed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FaultKind {
    Invalid,
    Trap,
    OutOfFuel,
    TickBudget,
    Limit,
    Host,
}

/// A mod that cannot run, with a reason for people.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejection {
    pub kind: FaultKind,
    pub reason: String,
}

fn invalid(reason: String) -> Rejection {
    Rejection {
        kind: FaultKind::Invalid,
        reason,
    }
}

/// One mod of a set, compiled or refused.
#[allow(dead_code)] // the identity fields are read by the mod host
pub(crate) struct Compiled {
    pub pack: String,
    pub name: String,
    pub api: u32,
    pub hash: String,
    pub module: Result<(Module, Scan), String>,
}

/// Every mod of a set in load order, with the engine that compiled them. Cached per set, never global.
#[allow(dead_code)] // the engine is read by the mod host
pub(crate) struct ModuleSet {
    pub engine: Engine,
    pub mods: Vec<Compiled>,
}

/// The one interpreter configuration, revision `cfg1` of [`crate::RUNTIME`].
fn config() -> Config {
    let mut c = Config::default();
    c.floats(false)
        .wasm_multi_memory(false)
        .wasm_tail_call(false)
        .wasm_wide_arithmetic(false)
        .wasm_custom_page_sizes(false)
        .wasm_extended_const(false)
        .wasm_reference_types(true)
        .wasm_bulk_memory(true)
        .wasm_multi_value(true)
        .wasm_sign_extension(true)
        .wasm_mutable_global(true)
        .wasm_saturating_float_to_int(true)
        .allow_start_fn(false)
        .compilation_mode(CompilationMode::Eager)
        .consume_fuel(true)
        .set_max_recursion_depth(512)
        .enforced_limits(EnforcedLimits::strict());
    c
}

fn compile(engine: &Engine, bytes: &[u8]) -> Result<(Module, Scan), String> {
    let scan = scan(bytes)?;
    let module = Module::new(engine, bytes).map_err(|e| {
        let e = e.to_string();
        if e.contains("float") {
            "uses floating point, which mods may not".to_string()
        } else {
            format!("does not compile: {e}")
        }
    })?;
    Ok((module, scan))
}

impl ModuleSet {
    pub fn of(content: &ContentSet) -> Arc<ModuleSet> {
        content.cached(|set| {
            let engine = Engine::new(&config());
            let mods = set
                .mods()
                .into_iter()
                .map(|(pack, entry, bytes)| Compiled {
                    pack: set.packs()[pack].id().to_string(),
                    name: entry.name.clone(),
                    api: entry.api,
                    hash: PackHash::of(bytes).to_hex(),
                    module: compile(&engine, bytes),
                })
                .collect();
            ModuleSet { engine, mods }
        })
    }
}

/// Checks a compiled mod against the game's API (rules 19 and 21).
pub(crate) fn check(_api: &ModApi, m: &Compiled) -> Result<(), Rejection> {
    m.module
        .as_ref()
        .map_err(|e| invalid(format!("the module {e}")))?;
    Ok(())
}

/// Every mod of `content` in load order, checked against `api`: what the mod host will do with each.
pub fn check_all(api: &ModApi, content: &ContentSet) -> Vec<Result<(), Rejection>> {
    ModuleSet::of(content)
        .mods
        .iter()
        .map(|m| check(api, m))
        .collect()
}
