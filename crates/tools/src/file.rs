//! The tool file (contract, The seam): its types, reading it with errors that name the block and field, and writing it.

use crate::{Dec, Form};
use schemars::JsonSchema;
use serde::de::{DeserializeOwned, Deserializer, Error as _};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The most bytes a tool file may have.
pub const MAX_BYTES: usize = 16 * 1024;

/// One tool: a titled list of controls, each editing one value of a game's config. Data only, with no logic.
///
/// Reading one checks its fields and their types. [`Tool::check`] checks the rest that needs no config, and
/// [`Tool::check_config`] checks it against a running config.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// The panel's title: plain text of at most 64 characters.
    #[schemars(length(max = 64))]
    pub title: String,
    /// The name of the game this tool is for.
    pub game: String,
    /// 1 to 32 controls, shown in this order.
    #[schemars(length(min = 1, max = 32))]
    pub blocks: Vec<Block>,
}

/// One control. Its first key names its kind and holds the RFC 6901 pointer of the value it edits, such as
/// "/jump_speed".
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum Block {
    /// A number dragged from `min` to `max` in steps of `step`, at most 10,000 of them. All three are in shown units,
    /// which are the stored value times `scale` (1 to 1,000,000, default 1).
    Slider {
        slider: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(length(max = 64))]
        label: Option<String>,
        r#as: Form,
        min: Dec,
        max: Dec,
        step: Dec,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(length(max = 64))]
        unit: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(range(min = 1, max = 1_000_000))]
        scale: Option<u32>,
    },
    /// A number typed or stepped, with the slider's fields.
    Number {
        number: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(length(max = 64))]
        label: Option<String>,
        r#as: Form,
        #[serde(skip_serializing_if = "Option::is_none")]
        min: Option<Dec>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max: Option<Dec>,
        #[serde(skip_serializing_if = "Option::is_none")]
        step: Option<Dec>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(length(max = 64))]
        unit: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(range(min = 1, max = 1_000_000))]
        scale: Option<u32>,
    },
    /// A boolean.
    Toggle {
        toggle: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(length(max = 64))]
        label: Option<String>,
    },
    /// One of 2 to 32 distinct JSON values.
    Choice {
        choice: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[schemars(length(max = 64))]
        label: Option<String>,
        #[schemars(length(min = 2, max = 32))]
        options: Vec<Value>,
    },
}

/// Why a tool is refused: the block, counted from 0, or `None` for the tool itself, and the field at fault.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{}{field}: {why}", .block.map_or(String::new(), |i| format!("block {i}, ")))]
pub struct ToolError {
    pub block: Option<usize>,
    pub field: String,
    pub why: String,
    /// What the field at fault could have been, where that is a short list.
    pub valid: Vec<String>,
}

impl ToolError {
    pub(crate) fn new(block: Option<usize>, field: &str, why: impl ToString) -> ToolError {
        ToolError {
            block,
            field: field.into(),
            why: why.to_string(),
            valid: Vec::new(),
        }
    }
}

impl Tool {
    /// Reads and checks a tool file's text, all but the checks that need a config.
    pub fn parse(text: &str) -> Result<Tool, ToolError> {
        let whole = |why: String| ToolError::new(None, "file", why);
        if text.len() > MAX_BYTES {
            return Err(whole(format!("is over {MAX_BYTES} bytes")));
        }
        let value = serde_json::from_str(text).map_err(|e| whole(e.to_string()))?;
        let tool = Tool::from_value(value)?;
        tool.check()?;
        Ok(tool)
    }

    /// Reads a tool from JSON, checking its fields and their types only.
    pub fn from_value(value: Value) -> Result<Tool, ToolError> {
        let mut fields = Fields::new(None, "file", value)?;
        let (title, game) = (fields.need("title")?, fields.need("game")?);
        let blocks: Vec<Value> = fields.need("blocks")?;
        fields.end()?;
        let blocks = blocks.into_iter().enumerate();
        Ok(Tool {
            title,
            game,
            blocks: blocks.map(read_block).collect::<Result<_, _>>()?,
        })
    }

    /// The text of this tool's file: one block to a line, or all on one line where that would pass [`MAX_BYTES`].
    pub fn to_json(&self) -> String {
        let blocks: Vec<String> = self.blocks.iter().map(json).collect();
        let (title, game) = (json(&self.title), json(&self.game));
        let text = format!(
            "{{\"title\": {title}, \"game\": {game}, \"blocks\": [\n  {}]}}\n",
            blocks.join(",\n  ")
        );
        if text.len() <= MAX_BYTES {
            text
        } else {
            self.compact()
        }
    }

    pub(crate) fn compact(&self) -> String {
        json(self)
    }

    /// The JSON schema of a tool file.
    pub fn schema() -> Value {
        schemars::schema_for!(Tool).to_value()
    }
}

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("a tool holds only JSON")
}

impl<'de> Deserialize<'de> for Tool {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Tool, D::Error> {
        Tool::from_value(Value::deserialize(from)?).map_err(D::Error::custom)
    }
}

/// The fields of one JSON object, taken by name, so an error can say which one is at fault.
pub(crate) struct Fields {
    block: Option<usize>,
    map: Map<String, Value>,
    /// Every field asked for, whether or not it was there.
    known: Vec<String>,
}

impl Fields {
    pub(crate) fn new(
        block: Option<usize>,
        field: &str,
        value: Value,
    ) -> Result<Fields, ToolError> {
        match value {
            Value::Object(map) => Ok(Fields {
                block,
                map,
                known: Vec::new(),
            }),
            _ => Err(ToolError::new(block, field, "is not a JSON object")),
        }
    }

    pub(crate) fn take<T: DeserializeOwned>(
        &mut self,
        field: &str,
    ) -> Result<Option<T>, ToolError> {
        self.known.push(field.into());
        let value = self.map.remove(field).unwrap_or_default();
        serde_json::from_value(value).map_err(|e| ToolError::new(self.block, field, e))
    }

    fn need<T: DeserializeOwned>(&mut self, field: &str) -> Result<T, ToolError> {
        let value = self.take(field)?;
        value.ok_or_else(|| ToolError::new(self.block, field, "is missing"))
    }

    /// Refuses any field not taken.
    pub(crate) fn end(self) -> Result<(), ToolError> {
        match self.map.keys().next() {
            Some(field) => Err(ToolError {
                valid: self.known,
                ..ToolError::new(self.block, field, "is an unknown field")
            }),
            None => Ok(()),
        }
    }
}

fn read_block((index, value): (usize, Value)) -> Result<Block, ToolError> {
    let mut f = Fields::new(Some(index), "blocks", value)?;
    let kinds = ["slider", "number", "toggle", "choice"];
    let kind = kinds.into_iter().find(|kind| f.map.contains_key(*kind));
    let block = match kind {
        Some("slider") => Block::Slider {
            slider: f.need("slider")?,
            label: f.take("label")?,
            r#as: f.need("as")?,
            min: f.need("min")?,
            max: f.need("max")?,
            step: f.need("step")?,
            unit: f.take("unit")?,
            scale: f.take("scale")?,
        },
        Some("number") => Block::Number {
            number: f.need("number")?,
            label: f.take("label")?,
            r#as: f.need("as")?,
            min: f.take("min")?,
            max: f.take("max")?,
            step: f.take("step")?,
            unit: f.take("unit")?,
            scale: f.take("scale")?,
        },
        Some("toggle") => Block::Toggle {
            toggle: f.need("toggle")?,
            label: f.take("label")?,
        },
        Some(_) => Block::Choice {
            choice: f.need("choice")?,
            label: f.take("label")?,
            options: f.need("options")?,
        },
        None => {
            let why = "names no kind: slider, number, toggle or choice";
            return Err(ToolError {
                valid: kinds.map(String::from).to_vec(),
                ..ToolError::new(Some(index), "blocks", why)
            });
        }
    };
    f.end()?;
    Ok(block)
}
