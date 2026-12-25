//! What a window does with on-demand tools (contract `docs/superpowers/specs/2026-12-24-on-demand-tools-contract.md`,
//! rules 9, 17, 18 and 20 to 24). Like `Rewind`, it has no window itself. Desktop only.

mod held;
mod list;
pub mod mail;

pub use held::Held;
pub use list::{Pick, ToolList};
