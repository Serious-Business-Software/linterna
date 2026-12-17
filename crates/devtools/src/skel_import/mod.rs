//! Skeleton importers (skeletal animation contract, rules 3 and 31): independent readers of Spine JSON exports
//! that write Linterna's `.skel.json`. Every number is read from its JSON text exactly, never through `f64`, so
//! the same export gives the same file on every machine. A feature that would change the pose and that the
//! `skel` runtime does not have is an error naming it, unless the caller lists it to be ignored, which drops it
//! with a warning; every such feature in a file is reported in one error.

pub mod dragonbones;
mod dragonbones_anim;
mod dragonbones_events;
mod dragonbones_mesh;
mod dragonbones_skins;
mod dragonbones_slots;
pub mod spine;
mod spine_anim;
mod spine_mesh;
mod spine_order;
mod spine_slots;

use fixed::{decimal_product_scaled, decimal_scaled};
use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;
use std::collections::BTreeSet;
use std::fmt;

/// An imported skeleton: its canonical `.skel.json` and the warnings for ignored features.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Imported {
    pub json: String,
    pub warnings: Vec<String>,
}

/// Why an import failed: every problem found, one per line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportError {
    pub problems: Vec<String>,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.problems.join("\n"))
    }
}

impl std::error::Error for ImportError {}

impl ImportError {
    pub fn one(problem: impl Into<String>) -> ImportError {
        ImportError {
            problems: vec![problem.into()],
        }
    }
}

/// The unsupported features met so far: refused, or dropped with a warning when the caller ignores them.
pub struct Features<'i> {
    ignore: &'i [String],
    refused: Vec<String>,
    warnings: Vec<String>,
    /// Deform offsets read so far, against [`MAX_DEFORM_OFFSETS`].
    offsets: usize,
    /// Every line recorded, so a repeated one is found without scanning the lists.
    seen: BTreeSet<String>,
}

impl<'i> Features<'i> {
    pub fn new(ignore: &'i [String]) -> Features<'i> {
        Features {
            ignore,
            refused: Vec::new(),
            warnings: Vec::new(),
            offsets: 0,
            seen: BTreeSet::new(),
        }
    }

    /// Records `feature` on `item`, once however often it is met. Returns true when it is ignored, so the
    /// caller drops it.
    pub fn unsupported(&mut self, feature: &str, item: &str) -> bool {
        let line = format!("{feature} ({item})");
        let ignored = self.ignore.iter().any(|f| f == feature);
        let (list, line) = match ignored {
            true => (&mut self.warnings, format!("ignored {line}")),
            false => (&mut self.refused, format!("unsupported: {line}")),
        };
        if self.seen.insert(line.clone()) {
            list.push(line);
        }
        ignored
    }

    /// Counts `n` more deform offsets before they are allocated, so a small export cannot ask for gigabytes of
    /// keys before validation (rule 32).
    pub fn spend_offsets(&mut self, n: usize, what: &str) -> Read<()> {
        self.offsets = self.offsets.saturating_add(n);
        if self.offsets > MAX_DEFORM_OFFSETS {
            return Err(ImportError::one(format!(
                "{what}: more than {MAX_DEFORM_OFFSETS} deform offsets in the export"
            )));
        }
        Ok(())
    }

    pub fn finish(self, json: String) -> Result<Imported, ImportError> {
        if self.refused.is_empty() {
            Ok(Imported {
                json,
                warnings: self.warnings,
            })
        } else {
            Err(ImportError {
                problems: self.refused,
            })
        }
    }
}

/// A JSON object read in file order, its values kept as raw text so that numbers are read exactly (rule 3).
pub struct Obj<'a> {
    pub fields: Vec<(String, &'a RawValue)>,
    /// What the object is, for error messages: `bone "hip"`.
    pub what: String,
}

struct Fields<'a>(Vec<(String, &'a RawValue)>);

impl<'de: 'a, 'a> Deserialize<'de> for Fields<'a> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Fields<'a>, D::Error> {
        struct V<'a>(std::marker::PhantomData<&'a ()>);
        impl<'de: 'a, 'a> Visitor<'de> for V<'a> {
            type Value = Fields<'a>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Fields<'a>, M::Error> {
                let mut fields = Vec::new();
                while let Some(entry) = map.next_entry::<String, &'a RawValue>()? {
                    fields.push(entry);
                }
                Ok(Fields(fields))
            }
        }
        d.deserialize_map(V(std::marker::PhantomData))
    }
}

pub type Read<T> = Result<T, ImportError>;

impl<'a> Obj<'a> {
    pub fn parse(raw: &'a str, what: impl Into<String>) -> Read<Obj<'a>> {
        let what = what.into();
        let fields = serde_json::from_str::<Fields>(raw)
            .map_err(|e| ImportError::one(format!("{what}: {e}")))?;
        Ok(Obj {
            fields: fields.0,
            what,
        })
    }

    pub fn raw(&self, key: &str) -> Option<&'a RawValue> {
        self.fields.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
    }

    fn bad(&self, key: &str, why: impl fmt::Display) -> ImportError {
        ImportError::one(format!("{} `{key}`: {why}", self.what))
    }

    pub fn de<T: serde::de::DeserializeOwned>(&self, key: &str) -> Read<Option<T>> {
        self.raw(key)
            .map(|v| serde_json::from_str(v.get()).map_err(|e| self.bad(key, e)))
            .transpose()
    }

    pub fn str(&self, key: &str) -> Read<Option<String>> {
        self.de(key)
    }

    pub fn flag(&self, key: &str, default: bool) -> Read<bool> {
        Ok(self.de(key)?.unwrap_or(default))
    }

    pub fn obj(&self, key: &str, what: impl Into<String>) -> Read<Option<Obj<'a>>> {
        self.raw(key).map(|v| Obj::parse(v.get(), what)).transpose()
    }

    pub fn list(&self, key: &str) -> Read<Vec<&'a RawValue>> {
        let list = self.de_borrowed(key)?.unwrap_or_default();
        if list.len() > MAX_LIST {
            return Err(self.bad(key, format!("more than {MAX_LIST} entries")));
        }
        Ok(list)
    }

    /// A list of items or keys, at most rule 5's 1024, checked before any is read.
    pub fn items(&self, key: &str) -> Read<Vec<&'a RawValue>> {
        let list = self.list(key)?;
        if list.len() > MAX_ITEMS {
            return Err(self.bad(key, format!("more than {MAX_ITEMS} entries")));
        }
        Ok(list)
    }

    /// Whether a number is present and not zero, judged from its digits so no rounding hides a small value.
    pub fn nonzero(&self, key: &str) -> bool {
        self.raw(key).is_some_and(|v| {
            let text = v.get();
            let mantissa = text.split(['e', 'E']).next().unwrap_or("");
            mantissa.bytes().any(|b| (b'1'..=b'9').contains(&b))
        })
    }

    fn de_borrowed(&self, key: &str) -> Read<Option<Vec<&'a RawValue>>> {
        self.raw(key)
            .map(|v| serde_json::from_str(v.get()).map_err(|e| self.bad(key, e)))
            .transpose()
    }

    /// A number times `scale`, or `default` when absent; it must fit an `i32`.
    pub fn num(&self, key: &str, scale: i64, default: i32) -> Read<i32> {
        self.scaled(key, |t| decimal_scaled(t, scale), default)
    }

    /// A whole number, or `default` when absent; a fraction is refused rather than rounded.
    pub fn int(&self, key: &str, default: i32) -> Read<i32> {
        if self.raw(key).is_some_and(|v| !is_integer(v.get())) {
            return Err(self.bad(key, "not a whole number"));
        }
        self.num(key, 1, default)
    }

    /// A length: the number times the asset scale (itself decimal text) times `scale`, rounded once.
    pub fn length(&self, key: &str, asset: &str, scale: i64) -> Read<i32> {
        self.scaled(key, |t| decimal_product_scaled(t, asset, scale), 0)
    }

    fn scaled(
        &self,
        key: &str,
        read: impl Fn(&str) -> Result<i64, fixed::ParseFxError>,
        default: i32,
    ) -> Read<i32> {
        let Some(v) = self.raw(key) else {
            return Ok(default);
        };
        let n = read(v.get()).map_err(|e| self.bad(key, format!("{e:?}")))?;
        i32::try_from(n).map_err(|_| self.bad(key, "out of range"))
    }
}

/// The most entries any one list may have (the longest a valid export needs is a weighted mesh's vertices).
pub const MAX_LIST: usize = 1 << 17;
/// Rule 5's item and key count.
pub const MAX_ITEMS: usize = skel::validate::MAX_ITEMS;
/// Rule 5's vertex count.
pub const MAX_VERTICES: usize = skel::validate::MAX_VERTICES;
/// Rule 5's triangle count.
pub const MAX_TRIANGLES: usize = skel::validate::MAX_TRIANGLES;
/// The most deform offsets one export may hold: one full timeline (4096 vertices by 1024 keys), 32 MB.
pub const MAX_DEFORM_OFFSETS: usize = 1 << 22;
/// Rule 32's JSON nesting limit.
pub const MAX_DEPTH: usize = 64;

/// A list of keys or items in `v`, at most [`MAX_ITEMS`].
pub fn items<'a>(v: &'a RawValue, what: &str) -> Read<Vec<&'a RawValue>> {
    let list: Vec<&RawValue> =
        serde_json::from_str(v.get()).map_err(|e| ImportError::one(format!("{what}: {e}")))?;
    if list.len() > MAX_ITEMS {
        return Err(ImportError::one(format!(
            "{what}: more than {MAX_ITEMS} entries"
        )));
    }
    Ok(list)
}

/// Whether JSON number text is a whole number: digits with an optional minus sign.
fn is_integer(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Refuses JSON nested deeper than [`MAX_DEPTH`], before it is parsed.
pub fn check_depth(text: &str) -> Read<()> {
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for b in text.bytes() {
        match (in_string, escaped, b) {
            (true, true, _) => escaped = false,
            (true, false, b'\\') => escaped = true,
            (true, false, b'"') => in_string = false,
            (true, false, _) => {}
            (false, _, b'"') => in_string = true,
            (false, _, b'[' | b'{') => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(ImportError::one(format!(
                        "JSON nested deeper than {MAX_DEPTH}"
                    )));
                }
            }
            (false, _, b']' | b'}') => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(())
}

/// One number of a list, times `scale`; `what` names it in errors.
pub fn number(v: &RawValue, scale: i64, what: &str) -> Read<i32> {
    let n =
        decimal_scaled(v.get(), scale).map_err(|e| ImportError::one(format!("{what}: {e:?}")))?;
    i32::try_from(n).map_err(|_| ImportError::one(format!("{what}: out of range")))
}

/// One whole number of a list; a fraction is refused rather than rounded.
pub fn whole(v: &RawValue, what: &str) -> Read<i32> {
    if !is_integer(v.get()) {
        return Err(ImportError::one(format!(
            "{what}: {} is not a whole number",
            v.get()
        )));
    }
    number(v, 1, what)
}

/// One length of a list: the number times the asset scale times `scale`, rounded once.
pub fn length(v: &RawValue, asset: &str, scale: i64, what: &str) -> Read<i32> {
    let n = decimal_product_scaled(v.get(), asset, scale)
        .map_err(|e| ImportError::one(format!("{what}: {e:?}")))?;
    i32::try_from(n).map_err(|_| ImportError::one(format!("{what}: out of range")))
}

/// `RRGGBBAA` hex text as a colour.
pub fn hex_color(text: &str) -> Option<game::Rgba> {
    let byte = |i: usize| u8::from_str_radix(text.get(i..i + 2)?, 16).ok();
    if text.len() != 8 {
        return None;
    }
    Some(game::Rgba::new(byte(0)?, byte(2)?, byte(4)?, byte(6)?))
}

/// Event keys in event timelines, sorted by time (stably): the n-th key at one time goes in the n-th timeline, so
/// keys at one time land in separate timelines (a timeline's times must increase) and fire in the order they were
/// listed (rule 16).
fn event_lines(mut keys: Vec<(u32, u16, skel::EventValues)>) -> Vec<skel::Timeline> {
    keys.sort_by_key(|k| k.0);
    let mut lines: Vec<Vec<(u32, u16, skel::EventValues)>> = Vec::new();
    let (mut at, mut n) = (None, 0);
    for k in keys {
        n = if at == Some(k.0) { n + 1 } else { 0 };
        at = Some(k.0);
        if lines.len() <= n {
            lines.push(Vec::new());
        }
        lines[n].push(k);
    }
    lines
        .into_iter()
        .map(|keys| skel::Timeline::Event { keys })
        .collect()
}
