//! CLDR cardinal plural categories for the integer counts the engine uses.

use crate::Locale;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// One CLDR cardinal plural category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluralCategory {
    /// Exactly zero, as in Arabic.
    Zero,
    /// A singular form.
    One,
    /// A dual form, as in Arabic.
    Two,
    /// A small plural form.
    Few,
    /// A large plural form.
    Many,
    /// The required fallback form.
    Other,
}

impl PluralCategory {
    /// The CLDR name, also used as the JSON plural-form key.
    pub const fn as_str(self) -> &'static str {
        match self {
            PluralCategory::Zero => "zero",
            PluralCategory::One => "one",
            PluralCategory::Two => "two",
            PluralCategory::Few => "few",
            PluralCategory::Many => "many",
            PluralCategory::Other => "other",
        }
    }
}

impl fmt::Display for PluralCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a plural category name was not one of the six CLDR names.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown plural category {0:?}")]
pub struct CategoryError(pub String);

impl FromStr for PluralCategory {
    type Err = CategoryError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "zero" => Ok(PluralCategory::Zero),
            "one" => Ok(PluralCategory::One),
            "two" => Ok(PluralCategory::Two),
            "few" => Ok(PluralCategory::Few),
            "many" => Ok(PluralCategory::Many),
            "other" => Ok(PluralCategory::Other),
            _ => Err(CategoryError(text.to_owned())),
        }
    }
}

const ONE_OTHER: &[PluralCategory] = &[PluralCategory::One, PluralCategory::Other];
const ONE_MANY_OTHER: &[PluralCategory] = &[
    PluralCategory::One,
    PluralCategory::Many,
    PluralCategory::Other,
];
const RUSSIAN: &[PluralCategory] = &[
    PluralCategory::One,
    PluralCategory::Few,
    PluralCategory::Many,
    PluralCategory::Other,
];
const CZECH: &[PluralCategory] = &[
    PluralCategory::One,
    PluralCategory::Few,
    PluralCategory::Many,
    PluralCategory::Other,
];
const ARABIC: &[PluralCategory] = &[
    PluralCategory::Zero,
    PluralCategory::One,
    PluralCategory::Two,
    PluralCategory::Few,
    PluralCategory::Many,
    PluralCategory::Other,
];
const OTHER: &[PluralCategory] = &[PluralCategory::Other];

/// Every category this locale can select.
///
/// ```
/// use locale::{Locale, PluralCategory, plural_categories};
///
/// let locale = Locale::parse("ru").unwrap();
/// assert!(plural_categories(&locale).contains(&PluralCategory::Few));
/// ```
pub fn plural_categories(locale: &Locale) -> &'static [PluralCategory] {
    match locale.language() {
        "ar" => ARABIC,
        "cs" => CZECH,
        "ru" | "pl" => RUSSIAN,
        "fr" | "es" | "it" => ONE_MANY_OTHER,
        "pt" => ONE_MANY_OTHER,
        "ja" | "ko" | "zh" => OTHER,
        _ => ONE_OTHER,
    }
}

/// Selects the cardinal plural category for an integer count.
///
/// Negative counts use their magnitude. The rules are CLDR's cardinal rules for integers, so
/// fractions and compact decimals are outside this function's contract.
///
/// ```
/// use locale::{Locale, PluralCategory, plural_category};
///
/// let russian = Locale::parse("ru").unwrap();
/// assert_eq!(plural_category(&russian, 22), PluralCategory::Few);
/// ```
pub fn plural_category(locale: &Locale, count: i64) -> PluralCategory {
    let n = count.unsigned_abs();
    match locale.language() {
        "ar" => {
            let last_two = n % 100;
            match n {
                0 => PluralCategory::Zero,
                1 => PluralCategory::One,
                2 => PluralCategory::Two,
                _ if (3..=10).contains(&last_two) => PluralCategory::Few,
                _ if (11..=99).contains(&last_two) => PluralCategory::Many,
                _ => PluralCategory::Other,
            }
        }
        "cs" => match n {
            1 => PluralCategory::One,
            2..=4 => PluralCategory::Few,
            _ => PluralCategory::Other,
        },
        "ru" => {
            let last = n % 10;
            let last_two = n % 100;
            if last == 1 && last_two != 11 {
                PluralCategory::One
            } else if (2..=4).contains(&last) && !(12..=14).contains(&last_two) {
                PluralCategory::Few
            } else if last == 0 || (5..=9).contains(&last) || (11..=14).contains(&last_two) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        "pl" => {
            let last = n % 10;
            let last_two = n % 100;
            if n == 1 {
                PluralCategory::One
            } else if (2..=4).contains(&last) && !(12..=14).contains(&last_two) {
                PluralCategory::Few
            } else if n != 1
                && (last == 0
                    || last == 1
                    || (5..=9).contains(&last)
                    || (12..=14).contains(&last_two))
            {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        "fr" => {
            if n <= 1 {
                PluralCategory::One
            } else if million(n) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        "es" | "it" => {
            if n == 1 {
                PluralCategory::One
            } else if million(n) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        // CLDR gives plain `pt` the Brazilian rule; only `pt-PT` counts exactly 1 as `one`.
        "pt" if locale.region() != Some("PT") => {
            if n <= 1 {
                PluralCategory::One
            } else if million(n) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        "pt" => {
            if n == 1 {
                PluralCategory::One
            } else if million(n) {
                PluralCategory::Many
            } else {
                PluralCategory::Other
            }
        }
        "ja" | "ko" | "zh" => PluralCategory::Other,
        _ if n == 1 => PluralCategory::One,
        _ => PluralCategory::Other,
    }
}

fn million(n: u64) -> bool {
    n != 0 && n.is_multiple_of(1_000_000)
}
