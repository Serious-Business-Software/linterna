//! Compiling a content set's mods once (rule 21) and checking them against a game's API.

use crate::api::ModApi;
use crate::scan::{Scan, scan};
use content::{ContentSet, PackHash};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wasmi::{
    CompilationMode, Config, EnforcedLimits, Engine, ExternType, FuncType, Module, ValType,
};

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

fn signature(ty: &FuncType) -> String {
    let list = |v: &[ValType]| {
        v.iter()
            .map(|t| format!("{t:?}").to_lowercase())
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!("({}) -> ({})", list(ty.params()), list(ty.results()))
}

/// The signature ABI 1 or the API gives an import, if it names anything.
fn expected(api: &ModApi, module: &str, name: &str) -> Option<(Vec<ValType>, Vec<ValType>)> {
    use ValType::{I32, I64};
    let i64s = |n: usize| vec![I64; n];
    Some(match (module, name) {
        ("linterna", "tick") => (vec![], vec![I32]),
        ("linterna", "rand") => (vec![I32, I32], vec![I32]),
        ("linterna", "get") => (vec![I32], vec![I64]),
        ("linterna", "set") => (vec![I32, I64], vec![]),
        ("linterna", "emit" | "log") => (vec![I32, I32], vec![]),
        ("fact", f) => (api.fact_index(f).map(|_| vec![])?, vec![I64]),
        ("command", c) => (
            i64s(api.commands[api.command_index(c)?].params.len()),
            vec![],
        ),
        ("table", cell) => {
            let (table, column) = cell.split_once('.')?;
            let spec = &api.tables[api.table_index(table)?];
            match column {
                "len" => (vec![], vec![I32]),
                c if spec.columns.iter().any(|n| n == c) => (vec![I32], vec![I64]),
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// Checks a compiled mod against the game's API (rules 19 and 21).
pub(crate) fn check(api: &ModApi, m: &Compiled) -> Result<(), Rejection> {
    let (module, scan) = m
        .module
        .as_ref()
        .map_err(|e| invalid(format!("the module {e}")))?;
    if !(api.oldest..=api.version).contains(&m.api) {
        let (a, b, n) = (api.oldest, api.version, m.api);
        return Err(invalid(format!(
            "written for API {n}; this game accepts {a} to {b}"
        )));
    }
    for import in module.imports() {
        let (md, name) = (import.module(), import.name());
        let ExternType::Func(ty) = import.ty() else {
            return Err(invalid(format!(
                "imports {md}.{name}, which is not a function; mods may only import functions"
            )));
        };
        let Some((params, results)) = expected(api, md, name) else {
            return Err(invalid(format!(
                "imports {md}.{name}, which is not part of the Linterna mod API"
            )));
        };
        if ty.params() != params.as_slice() || ty.results() != results.as_slice() {
            let want = signature(&FuncType::new(params, results));
            return Err(invalid(format!(
                "imports {md}.{name} as {}, but it is {want}",
                signature(ty)
            )));
        }
    }
    let limits = &api.limits;
    if scan.pages > limits.memory_pages {
        return Err(invalid(format!(
            "starts with {} memory pages, more than the limit of {}",
            scan.pages, limits.memory_pages
        )));
    }
    if scan.data_bytes > u64::from(limits.data_bytes) {
        return Err(invalid(format!(
            "has {} bytes of data, more than the limit of {}",
            scan.data_bytes, limits.data_bytes
        )));
    }
    for hook in &api.hooks {
        let Some(found) = module.get_export(&hook.name) else {
            continue;
        };
        let results = if hook.returns {
            vec![ValType::I64]
        } else {
            vec![]
        };
        let want = FuncType::new(vec![ValType::I64; hook.params.len()], results);
        if !matches!(&found, ExternType::Func(ty) if *ty == want) {
            return Err(invalid(format!(
                "exports the hook {} with the wrong type; it is {}",
                hook.name,
                signature(&want)
            )));
        }
    }
    if scan.charge() > limits.fuel_per_call {
        let reason = format!(
            "costs {} fuel to start, more than a call's {}",
            scan.charge(),
            limits.fuel_per_call
        );
        return Err(Rejection {
            kind: FaultKind::Limit,
            reason,
        });
    }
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
