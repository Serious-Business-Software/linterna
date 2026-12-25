//! On-demand tools: small data files that name config values and the controls to edit them with, opened as a panel by a
//! running game's window (`docs/superpowers/specs/2026-12-24-on-demand-tools-contract.md`). This crate has no window,
//! no clock and no game type.
#![forbid(unsafe_code)]

mod caller;
mod check;
mod decimal;
mod disk;
mod file;
mod files;
mod history;
mod mailbox;
mod number;
mod prefs;
mod shelf;
mod splice;
mod steps;
mod typed;
mod window;

pub use caller::{Answer, Caller};
pub use check::check_name;
pub use decimal::Dec;
pub use disk::{ApplyError, Conflict};
pub use file::{Block, MAX_BYTES, Tool, ToolError};
pub use files::replace;
pub use history::{Edit, History, MAX_HISTORY};
pub use mailbox::{Report, Status};
pub use number::{Form, MAX_SCALE, NumberError, Units};
pub use prefs::{NumberStyle, Prefs, PrefsWatch, Side};
pub use shelf::{Listed, Shelf, ToolsError};
pub use splice::{SpliceError, splice};
pub use steps::{MAX_STEPS, Steps};
pub use window::{Asked, Want, Window};
