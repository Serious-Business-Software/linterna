//! Locale-aware integer and fixed-point formatting without floating point.

use crate::Locale;
use fixed::Fx;

struct Symbols {
    decimal: &'static str,
    group: &'static str,
    primary: usize,
    secondary: usize,
}

fn symbols(locale: &Locale) -> Symbols {
    match locale.language() {
        "de" => Symbols {
            decimal: ",",
            group: ".",
            primary: 3,
            secondary: 3,
        },
        "fr" => Symbols {
            decimal: ",",
            group: "\u{202f}",
            primary: 3,
            secondary: 3,
        },
        "es" | "it" | "pt" => Symbols {
            decimal: ",",
            group: ".",
            primary: 3,
            secondary: 3,
        },
        "ru" | "pl" | "cs" => Symbols {
            decimal: ",",
            group: "\u{a0}",
            primary: 3,
            secondary: 3,
        },
        "ar" => Symbols {
            decimal: "\u{66b}",
            group: "\u{66c}",
            primary: 3,
            secondary: 3,
        },
        "fa" => Symbols {
            decimal: "\u{66b}",
            group: "\u{66c}",
            primary: 3,
            secondary: 3,
        },
        "hi" => Symbols {
            decimal: ".",
            group: ",",
            primary: 3,
            secondary: 2,
        },
        _ => Symbols {
            decimal: ".",
            group: ",",
            primary: 3,
            secondary: 3,
        },
    }
}

/// Formats a signed integer with the locale's grouping separator and digit groups.
///
/// ```
/// use locale::{Locale, format_integer};
///
/// let hi = Locale::parse("hi-IN").unwrap();
/// assert_eq!(format_integer(&hi, 1_234_567), "12,34,567");
/// ```
pub fn format_integer(locale: &Locale, value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let sep = symbols(locale);
    grouped(&digits, &sep, negative)
}

/// Formats an [`Fx`] value with exactly `decimals` fractional digits, rounded half away from zero.
///
/// Values with more than nine requested decimals are formatted with nine, because Q16.16 carries
/// no meaningful precision beyond that. Grouping is applied to the integer part only.
///
/// ```
/// use fixed::Fx;
/// use locale::{Locale, format_fx};
///
/// let de = Locale::parse("de").unwrap();
/// assert_eq!(format_fx(&de, Fx::parse("1234.5").unwrap(), 1), "1.234,5");
/// ```
pub fn format_fx(locale: &Locale, value: Fx, decimals: u32) -> String {
    let decimals = decimals.min(9);
    let places = 10_i64.pow(decimals);
    let raw = i64::from(value.raw());
    let negative = raw < 0;
    let scaled = (raw.unsigned_abs() as i64 * places + (1 << 15)) >> 16;
    let negative = negative && scaled != 0;
    let whole = scaled / places;
    let fraction = scaled % places;
    let sep = symbols(locale);
    let mut out = grouped(&whole.to_string(), &sep, negative);
    if decimals > 0 {
        out.push_str(sep.decimal);
        let text = fraction.to_string();
        for _ in text.len()..decimals as usize {
            out.push('0');
        }
        out.push_str(&text);
    }
    out
}

fn grouped(digits: &str, symbols: &Symbols, negative: bool) -> String {
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    let len = digits.len();
    let primary = symbols.primary;
    let secondary = symbols.secondary;
    if len <= primary {
        out.push_str(digits);
        return out;
    }
    let mut first = (len - primary) % secondary;
    if first == 0 {
        first = secondary;
    }
    out.push_str(&digits[..first]);
    let mut pos = first;
    while len - pos > primary {
        out.push_str(symbols.group);
        out.push_str(&digits[pos..pos + secondary]);
        pos += secondary;
    }
    out.push_str(symbols.group);
    out.push_str(&digits[pos..]);
    out
}
