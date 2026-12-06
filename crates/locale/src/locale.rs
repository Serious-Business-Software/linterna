//! BCP 47 locale identifiers with the language, optional script and optional region.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// Why a locale tag could not be parsed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TagError {
    /// The tag was empty.
    #[error("locale tag is empty")]
    Empty,
    /// The language subtag was not 2 or 3 ASCII letters.
    #[error("invalid language subtag {0:?}: expected 2 or 3 ASCII letters")]
    InvalidLanguage(String),
    /// The script subtag was not exactly four ASCII letters.
    #[error("invalid script subtag {0:?}: expected exactly 4 ASCII letters")]
    InvalidScript(String),
    /// The region subtag was not two ASCII letters or three digits.
    #[error("invalid region subtag {0:?}: expected 2 ASCII letters or 3 digits")]
    InvalidRegion(String),
    /// A subtag followed the language, script and region.
    #[error("unexpected subtag {0:?} after language, script and region")]
    UnexpectedSubtag(String),
}

/// A normalized locale tag such as `en`, `es-419`, `pt-BR` or `zh-Hant-TW`.
///
/// Parsing is case-insensitive. The language is lowercase, the script is titlecase and the
/// region is uppercase.
///
/// ```
/// use locale::Locale;
///
/// assert_eq!(Locale::parse("ZH-hant-tw").unwrap().to_string(), "zh-Hant-TW");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Locale {
    language: String,
    script: Option<String>,
    region: Option<String>,
}

impl Locale {
    /// Parses and normalizes a language tag.
    pub fn parse(tag: &str) -> Result<Locale, TagError> {
        if tag.is_empty() {
            return Err(TagError::Empty);
        }
        let mut parts = tag.split('-');
        let language = parts.next().unwrap_or_default();
        if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic())
        {
            return Err(TagError::InvalidLanguage(language.to_owned()));
        }
        let mut script = None;
        let mut region = None;
        if let Some(part) = parts.next() {
            if part.len() == 4 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
                script = Some(titlecase(part));
            } else if is_region(part) {
                region = Some(region_case(part));
            } else {
                return Err(invalid_subtag(part));
            }
        }
        if let Some(part) = parts.next() {
            if script.is_some() && is_region(part) {
                region = Some(region_case(part));
            } else {
                return Err(invalid_subtag(part));
            }
        }
        if let Some(part) = parts.next() {
            return Err(TagError::UnexpectedSubtag(part.to_owned()));
        }
        Ok(Locale {
            language: language.to_ascii_lowercase(),
            script,
            region,
        })
    }

    /// The lowercase language subtag.
    pub fn language(&self) -> &str {
        &self.language
    }

    /// The titlecase script subtag, when one was given or inferred by a fallback.
    pub fn script(&self) -> Option<&str> {
        self.script.as_deref()
    }

    /// The uppercase alphabetic or three-digit region subtag.
    pub fn region(&self) -> Option<&str> {
        self.region.as_deref()
    }

    /// This locale's writing direction, from its script or language.
    ///
    /// ```
    /// use locale::{Direction, Locale};
    ///
    /// assert_eq!(Locale::parse("he").unwrap().direction(), Direction::Rtl);
    /// ```
    pub fn direction(&self) -> crate::Direction {
        crate::direction(self)
    }

    /// True when this locale writes right to left.
    pub fn is_rtl(&self) -> bool {
        self.direction().is_rtl()
    }

    /// The fallback chain from this locale through its parents to `default`.
    ///
    /// The locale itself is first and the default is last. Spanish regional locales try `es-419`
    /// before `es`, and Chinese regional locales try their inferred script before the default.
    ///
    /// ```
    /// use locale::Locale;
    ///
    /// let tags: Vec<String> = Locale::parse("es-MX")
    ///     .unwrap()
    ///     .fallback_chain(&Locale::parse("en").unwrap())
    ///     .iter()
    ///     .map(ToString::to_string)
    ///     .collect();
    /// assert_eq!(tags, ["es-MX", "es-419", "es", "en"]);
    /// ```
    pub fn fallback_chain(&self, default: &Locale) -> Vec<Locale> {
        let mut chain = vec![self.clone()];
        let mut current = self.clone();
        while let Some(next) = current.parent() {
            if chain.contains(&next) {
                break;
            }
            let reached_default = next == *default;
            chain.push(next.clone());
            if reached_default {
                break;
            }
            current = next;
        }
        if !chain.contains(default) {
            chain.push(default.clone());
        }
        chain
    }

    fn parent(&self) -> Option<Locale> {
        if let Some(region) = &self.region {
            if let Some(script) = &self.script {
                return Some(parts(&self.language, Some(script), None));
            }
            if self.language == "es" && latin_america(region) {
                return Some(parts("es", None, Some("419")));
            }
            if self.language == "zh" {
                let script = match region.as_str() {
                    "TW" | "HK" | "MO" => Some("Hant"),
                    "CN" | "SG" => Some("Hans"),
                    _ => None,
                };
                if let Some(script) = script {
                    return Some(parts("zh", Some(script), None));
                }
            }
            return Some(parts(&self.language, None, None));
        }
        if self.script.is_some() {
            if self.language == "zh" {
                return None;
            }
            return Some(parts(&self.language, None, None));
        }
        None
    }
}

fn parts(language: &str, script: Option<&str>, region: Option<&str>) -> Locale {
    Locale {
        language: language.to_owned(),
        script: script.map(str::to_owned),
        region: region.map(str::to_owned),
    }
}

fn latin_america(region: &str) -> bool {
    matches!(
        region,
        "AR" | "BO"
            | "CL"
            | "CO"
            | "CR"
            | "CU"
            | "DO"
            | "EC"
            | "GT"
            | "HN"
            | "MX"
            | "NI"
            | "PA"
            | "PE"
            | "PR"
            | "PY"
            | "SV"
            | "US"
            | "UY"
            | "VE"
    )
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.language)?;
        if let Some(script) = &self.script {
            write!(f, "-{script}")?;
        }
        if let Some(region) = &self.region {
            write!(f, "-{region}")?;
        }
        Ok(())
    }
}

impl FromStr for Locale {
    type Err = TagError;

    fn from_str(tag: &str) -> Result<Self, Self::Err> {
        Locale::parse(tag)
    }
}

impl Serialize for Locale {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Locale {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let tag = String::deserialize(deserializer)?;
        Locale::parse(&tag).map_err(serde::de::Error::custom)
    }
}

fn is_region(part: &str) -> bool {
    (part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()))
        || (part.len() == 3 && part.bytes().all(|b| b.is_ascii_digit()))
}

fn region_case(part: &str) -> String {
    part.to_ascii_uppercase()
}

fn titlecase(part: &str) -> String {
    let mut bytes = part.to_ascii_lowercase().into_bytes();
    if let Some(first) = bytes.first_mut() {
        first.make_ascii_uppercase();
    }
    String::from_utf8(bytes).expect("ASCII subtags stay valid UTF-8")
}

fn invalid_subtag(part: &str) -> TagError {
    if part.len() == 4 {
        TagError::InvalidScript(part.to_owned())
    } else {
        TagError::InvalidRegion(part.to_owned())
    }
}
