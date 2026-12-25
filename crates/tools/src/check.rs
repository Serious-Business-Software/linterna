//! Whether a tool can be opened: what its file alone decides (contract rules 1, 3 and 4), and apart from that, whether it
//! fits a config (rule 2).

use crate::decimal::Num;
use crate::file::{Block, MAX_BYTES, Tool, ToolError};
use crate::{Form, Steps, Units};
use serde_json::Value;

/// The most characters in a title, label or unit.
const MAX_TEXT: usize = 64;

/// Checks a tool's name, which is also its file's: 1 to 48 of `a-z`, `0-9` and `-`, starting with a letter.
pub fn check_name(name: &str) -> Result<(), ToolError> {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let letter = name.starts_with(|c: char| c.is_ascii_lowercase());
    match letter && name.len() <= 48 && name.chars().all(plain) {
        true => Ok(()),
        false => {
            let why = "must be 1 to 48 characters of a-z, 0-9 and -, starting with a letter";
            Err(ToolError::new(None, "name", why))
        }
    }
}

fn check_text(text: &str) -> Result<(), String> {
    match text.chars().count() <= MAX_TEXT && !text.contains(char::is_control) {
        true => Ok(()),
        false => Err(format!(
            "must be plain text of at most {MAX_TEXT} characters"
        )),
    }
}

type Fault = (&'static str, String);

impl Block {
    /// The key that names this block's kind, which is also the field that holds its pointer.
    pub fn kind(&self) -> &'static str {
        match self {
            Block::Slider { .. } => "slider",
            Block::Number { .. } => "number",
            Block::Toggle { .. } => "toggle",
            Block::Choice { .. } => "choice",
        }
    }

    /// The pointer of the value this block edits.
    pub fn pointer(&self) -> &str {
        match self {
            Block::Slider { slider: at, .. }
            | Block::Number { number: at, .. }
            | Block::Toggle { toggle: at, .. }
            | Block::Choice { choice: at, .. } => at,
        }
    }

    /// The form and scale of a slider or number that [`Tool::check`] accepts.
    pub fn units(&self) -> Option<Units> {
        self.form()
            .and_then(|(form, scale)| Units::new(form, scale).ok())
    }

    /// The steps of a slider that [`Tool::check`] accepts. It tries every step, so keep the result.
    pub fn steps(&self) -> Option<Steps> {
        match self {
            Block::Slider { min, max, step, .. } => Steps::new(self.units()?, min, max, step).ok(),
            _ => None,
        }
    }

    fn form(&self) -> Option<(Form, u32)> {
        match self {
            Block::Slider { r#as, scale, .. } | Block::Number { r#as, scale, .. } => {
                Some((*r#as, scale.unwrap_or(1)))
            }
            _ => None,
        }
    }

    fn check(&self) -> Result<(), Fault> {
        let (label, unit) = match self {
            Block::Slider { label, unit, .. } | Block::Number { label, unit, .. } => (label, unit),
            Block::Toggle { label, .. } | Block::Choice { label, .. } => (label, &None),
        };
        for (field, text) in [("label", label), ("unit", unit)] {
            check_text(text.as_deref().unwrap_or("")).map_err(|why| (field, why))?;
        }
        let Some((form, scale)) = self.form() else {
            return Ok(());
        };
        let units = Units::new(form, scale).map_err(|e| ("scale", e.to_string()))?;
        let numbers = match self {
            Block::Slider { min, max, step, .. } => Steps::new(units, min, max, step).map(|_| ()),
            Block::Number { min, max, step, .. } => {
                units.check(min.as_ref(), max.as_ref(), step.as_ref())
            }
            _ => Ok(()),
        };
        numbers.map_err(|(field, e)| (field, e.to_string()))
    }

    /// Whether two values at this block's pointer are the same one, however each is written: 16 and 16.0, or "0.5" and
    /// "0.50" in an `fx_text` block.
    pub(crate) fn same(&self, a: &Value, b: &Value) -> bool {
        let key = |value| Some(self.units()?.read(value).ok()?.key);
        match (key(a), key(b)) {
            (Some(a), Some(b)) => a == b,
            _ => same(a, b),
        }
    }

    /// Whether the value at this block's pointer is one it can edit.
    fn check_value(&self, value: &Value) -> Result<(), Fault> {
        let misfit = |why: String| Err((self.kind(), why));
        match self {
            Block::Toggle { .. } if !value.is_boolean() => {
                misfit("the value is not a boolean".into())
            }
            Block::Toggle { .. } => Ok(()),
            Block::Choice { options, .. } => {
                let twice = |(i, a): (usize, &Value)| options[..i].iter().any(|b| same(a, b));
                if !(2..=32).contains(&options.len()) || options.iter().enumerate().any(twice) {
                    return Err(("options", "must be 2 to 32 distinct values".into()));
                }
                match options.iter().any(|option| same(option, value)) {
                    true => Ok(()),
                    false => misfit("the value is none of the options".into()),
                }
            }
            _ => match self.units().map(|units| units.show(value)) {
                Some(Err(why)) => misfit(why.to_string()),
                _ => Ok(()),
            },
        }
    }
}

impl Tool {
    /// Checks everything the file alone decides: its size, its texts, and the numbers of every slider and number block.
    pub fn check(&self) -> Result<(), ToolError> {
        let tool = |field, why: String| Err(ToolError::new(None, field, why));
        if !(1..=32).contains(&self.blocks.len()) {
            return tool("blocks", "must be 1 to 32 blocks".into());
        }
        if self.compact().len() > MAX_BYTES {
            return tool("file", format!("is over {MAX_BYTES} bytes"));
        }
        check_text(&self.title).or_else(|why| tool("title", why))?;
        for (i, block) in self.blocks.iter().enumerate() {
            let fault = |(field, why)| ToolError::new(Some(i), field, why);
            block.check().map_err(fault)?;
        }
        Ok(())
    }

    /// Checks the pointers and the values they name against `config`, which must be complete: the game's own config
    /// written out, with every default filled in. Call [`Tool::check`] first.
    pub fn check_config(&self, config: &Value) -> Result<(), ToolError> {
        for (i, block) in self.blocks.iter().enumerate() {
            let at = block.pointer();
            let fault = |(field, why)| ToolError::new(Some(i), field, why);
            let here = |why: String| fault((block.kind(), why));
            // `Value::pointer` reads a stray `~` as itself, which would let two texts name one value.
            let escaped = |rest: &str| rest.starts_with(['0', '1']);
            if !(at.is_empty() || at.starts_with('/')) || !at.split('~').skip(1).all(escaped) {
                return Err(here(format!("{at:?} is not a JSON pointer")));
            }
            for (j, other) in self.blocks[..i].iter().enumerate() {
                let other = other.pointer();
                let holds = |a: &str, b: &str| {
                    b.strip_prefix(a)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                };
                if holds(at, other) || holds(other, at) {
                    return Err(here(format!("{at:?} overlaps {other:?} of block {j}")));
                }
            }
            let value = config.pointer(at);
            let value = value.ok_or_else(|| here(format!("the config has no {at:?}")))?;
            block.check_value(value).map_err(fault)?;
        }
        Ok(())
    }
}

/// Whether two JSON values are equal, with 16 equal to 16.0 as every config reads them.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            Num::parse(&a.to_string()) == Num::parse(&b.to_string())
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            let has = |(key, a)| b.get(key).is_some_and(|b| same(a, b));
            a.len() == b.len() && a.iter().all(has)
        }
        _ => a == b,
    }
}
