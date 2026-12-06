//! Deterministic localization data: BCP 47 locale tags, string tables, messages, numbers and direction.
#![forbid(unsafe_code)]

pub mod catalog;
pub mod direction;
pub mod locale;
pub mod message;
pub mod number;
pub mod plural;
pub mod table;

pub use catalog::{Catalog, LocaleCatalog};
pub use direction::{Direction, direction};
pub use locale::{Locale, TagError};
pub use message::{Arg, Args, FormatError, Message};
pub use number::{format_fx, format_integer};
pub use plural::{CategoryError, PluralCategory, plural_categories, plural_category};
pub use table::{StringTable, TableError};
