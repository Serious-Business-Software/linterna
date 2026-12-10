//! Material pipelines (render contract, the WGSL ABI and Fixed rules 10 and 12). Each material shader a game
//! registers is composed with the engine's family entry points (`shader/families.wgsl`) and made into one pipeline
//! per vertex stage it draws with. A material that has no pipeline draws its items plainly.

const FAMILIES: &str = include_str!("shader/families.wgsl");

/// The module a material's pipelines are made from: its composed module (`shader::check`) followed by the family
/// entry points, which `ln_sprite` and the frame block serve for every family.
pub fn family_module(composed: &str) -> String {
    format!("{composed}\n{FAMILIES}")
}
