#![forbid(unsafe_code)]
//! Gameplay mods: WebAssembly modules inside content packs, run by the pure-Rust `wasmi` interpreter with floats
//! refused, fuel limits and a narrow host API that each game shapes (contract
//! `docs/superpowers/specs/2026-12-20-mods-runtime-content-contract.md`).

mod abi;
pub mod api;
mod call;
mod host;
mod module;
mod scan;
mod view;

pub use api::{CommandSpec, FactSpec, HookSpec, ModApi, ModLimits, TableSpec};
pub use host::{Fault, ModHost, Slot};
pub use module::{FaultKind, Rejection, check_all};
pub use view::{Command, ModView, Outcome};

/// The mod runtime: the ABI, the interpreter version and the `wasmi::Config` revision (rule 23). Equal to
/// `content::MODS_RUNTIME`, which replays and saves record; a replay recorded under another runtime is refused.
pub const RUNTIME: &str = "abi1+wasmi2.0.6+cfg2";
