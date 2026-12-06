//! Deterministic localization data: BCP 47 locale tags, string tables, messages, numbers and direction.
#![forbid(unsafe_code)]

pub mod locale;
pub mod plural;

pub use locale::{Locale, TagError};
pub use plural::{CategoryError, PluralCategory, plural_categories, plural_category};
