//! Left-to-right and right-to-left text direction.

use crate::Locale;
use serde::{Deserialize, Serialize};
use std::fmt;

/// The writing direction of a locale's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// Left to right.
    Ltr,
    /// Right to left.
    Rtl,
}

impl Direction {
    /// The lowercase short name, `ltr` or `rtl`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Direction::Ltr => "ltr",
            Direction::Rtl => "rtl",
        }
    }

    /// True for [`Direction::Rtl`].
    pub const fn is_rtl(self) -> bool {
        matches!(self, Direction::Rtl)
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Reports a locale's direction from its script when one is present, otherwise from its language.
///
/// ```
/// use locale::{Direction, Locale, direction};
///
/// assert_eq!(direction(&Locale::parse("ar").unwrap()), Direction::Rtl);
/// assert_eq!(direction(&Locale::parse("az-Latn").unwrap()), Direction::Ltr);
/// ```
pub fn direction(locale: &Locale) -> Direction {
    if let Some(script) = locale.script() {
        return if rtl_script(script) {
            Direction::Rtl
        } else {
            Direction::Ltr
        };
    }
    if matches!(
        locale.language(),
        "ar" | "he"
            | "fa"
            | "ur"
            | "ps"
            | "dv"
            | "ku"
            | "yi"
            | "ug"
            | "sd"
            | "ckb"
            | "prs"
            | "haz"
            | "bal"
            | "ks"
            | "lrc"
            | "mzn"
            | "pnb"
            | "skr"
            | "glk"
    ) {
        Direction::Rtl
    } else {
        Direction::Ltr
    }
}

fn rtl_script(script: &str) -> bool {
    matches!(
        script,
        "Adlm"
            | "Arab"
            | "Armi"
            | "Avst"
            | "Chrs"
            | "Cprt"
            | "Elym"
            | "Hatr"
            | "Hebr"
            | "Hung"
            | "Khar"
            | "Lydi"
            | "Mand"
            | "Mani"
            | "Mend"
            | "Merc"
            | "Mero"
            | "Narb"
            | "Nbat"
            | "Nkoo"
            | "Orkh"
            | "Palm"
            | "Phli"
            | "Phnx"
            | "Prti"
            | "Rohg"
            | "Samr"
            | "Sarb"
            | "Sogd"
            | "Sogo"
            | "Syrc"
            | "Thaa"
            | "Yezi"
    )
}
