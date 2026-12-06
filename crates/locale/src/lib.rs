//! Deterministic localization data: BCP 47 locale tags, string tables, messages, numbers and direction.
#![forbid(unsafe_code)]

pub mod locale;

pub use locale::{Locale, TagError};
