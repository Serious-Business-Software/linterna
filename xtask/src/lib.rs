#![forbid(unsafe_code)]

pub mod gate;

pub use gate::checks::size::changed_source_lines;
pub use gate::report::{Report, Status, Tier};
