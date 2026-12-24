//! Conformance test 1 of the on-demand tools contract, the file itself (The seam, rule 1): reading, refusing, writing back
//! and the schema.

use serde_json::{Value, json};
use tools::{Block, Dec, Form, MAX_BYTES, Tool, ToolError};

const JUMP: &str = r#"{"title": "Jump", "game": "platformer", "blocks": [
  {"slider": "/jump_speed", "label": "Jump speed", "as": "fx_raw", "min": "0.1", "max": "1", "step": "0.01"},
  {"slider": "/gravity", "label": "Gravity", "as": "fx_raw", "min": "0.005", "max": "0.05", "step": "0.001"}]}"#;

fn every_kind() -> Value {
    json!({"title": "All \"kinds\"", "game": "g", "blocks": [
        {"slider": "/a", "as": "int", "min": "0", "max": "0600", "step": "60.00", "unit": "px/s", "scale": 60},
        {"number": "/b", "as": "fx_text"},
        {"number": "/c", "label": "C", "as": "float", "min": "-1", "max": "1", "step": "0.5", "unit": "m", "scale": 2},
        {"toggle": "/d"},
        {"toggle": "/e", "label": "E"},
        {"choice": "/f", "options": ["easy", 2, 2.5, null, {"k": [true]}]}
    ]})
}

fn refusal(tool: Value) -> ToolError {
    let error = Tool::from_value(tool.clone()).expect_err("must be refused");
    assert_eq!(Tool::parse(&tool.to_string()), Err(error.clone()));
    error
}

/// A one-block tool with `block` at index 1, after a good one.
fn block_refusal(block: Value) -> (Option<usize>, String, String) {
    let error = refusal(json!({"title": "T", "game": "g", "blocks": [{"toggle": "/ok"}, block]}));
    (error.block, error.field, error.why)
}

#[test]
fn the_contract_example_parses() {
    let tool = Tool::parse(JUMP).unwrap();
    assert_eq!(
        (tool.title.as_str(), tool.game.as_str()),
        ("Jump", "platformer")
    );
    assert_eq!(tool.blocks.len(), 2);
    let speed = Block::Slider {
        slider: "/jump_speed".into(),
        label: Some("Jump speed".into()),
        r#as: Form::FxRaw,
        min: Dec::new("0.1").unwrap(),
        max: Dec::new("1").unwrap(),
        step: Dec::new("0.01").unwrap(),
        unit: None,
        scale: None,
    };
    assert_eq!(tool.blocks[0], speed);
}

#[test]
fn a_tool_writes_back_to_an_equal_one() {
    for text in [JUMP.to_string(), every_kind().to_string()] {
        let tool = Tool::from_value(serde_json::from_str(&text).unwrap()).unwrap();
        let written = tool.to_json();
        assert_eq!(
            Tool::from_value(serde_json::from_str(&written).unwrap()).unwrap(),
            tool
        );
        // Nothing is added, dropped or reworded, "0600" and "60.00" included.
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&written).unwrap(), value);
        assert_eq!(serde_json::to_value(&tool).unwrap(), value);
        // One block to a line, with the kind first.
        assert_eq!(written.lines().count(), tool.blocks.len() + 1);
        assert!(
            written
                .lines()
                .nth(1)
                .unwrap()
                .starts_with("  {\"slider\":"),
            "{written}"
        );
    }
}

#[test]
fn a_tool_can_be_read_as_part_of_a_command() {
    let tool: Tool = serde_json::from_value(every_kind()).unwrap();
    assert_eq!(tool.blocks.len(), 6);
    let mut bad = every_kind();
    bad["blocks"][3]["max"] = json!("1");
    let error = serde_json::from_value::<Tool>(bad).unwrap_err().to_string();
    assert_eq!(error, "block 3, max: is an unknown field");
}

#[test]
fn a_bad_tool_names_its_field() {
    let cases = [
        (json!([]), "file"),
        (json!({"game": "g", "blocks": []}), "title"),
        (json!({"title": "T", "blocks": []}), "game"),
        (json!({"title": "T", "game": "g"}), "blocks"),
        (json!({"title": 5, "game": "g", "blocks": []}), "title"),
        (json!({"title": "T", "game": "g", "blocks": {}}), "blocks"),
        (
            json!({"title": "T", "game": "g", "blocks": [], "if": "x"}),
            "if",
        ),
    ];
    for (tool, field) in cases {
        let error = refusal(tool);
        assert_eq!(
            (error.block, error.field.as_str()),
            (None, field),
            "{error}"
        );
    }
}

#[test]
fn a_bad_block_names_its_index_and_field() {
    let slider = json!({"slider": "/a", "as": "int", "min": "0", "max": "9", "step": "1"});
    for missing in ["as", "min", "max", "step"] {
        let mut block = slider.clone();
        block.as_object_mut().unwrap().remove(missing);
        assert_eq!(
            block_refusal(block),
            (Some(1), missing.into(), "is missing".into())
        );
    }
    for (field, bad) in [
        ("slider", json!(5)),
        ("label", json!(5)),
        ("as", json!("fx")),
        ("min", json!(0)),
        ("max", json!("1e3")),
        ("step", json!("")),
        ("unit", json!([])),
        ("scale", json!(1.5)),
        ("scale", json!(-1)),
        ("options", json!([1, 2])),
        ("toggle", json!("/b")),
        ("when", json!("x > 1")),
    ] {
        let mut block = slider.clone();
        block[field] = bad;
        let (index, named, why) = block_refusal(block);
        assert_eq!((index, named.as_str()), (Some(1), field), "{why}");
    }
    for (block, field) in [
        (json!({"number": "/a"}), "as"),
        (json!({"toggle": "/a", "as": "int"}), "as"),
        (json!({"toggle": null}), "toggle"),
        (json!({"choice": "/a"}), "options"),
        (json!({"choice": "/a", "options": "x"}), "options"),
        (
            json!({"choice": "/a", "options": [1, 2], "min": "0"}),
            "min",
        ),
        (json!({"knob": "/a"}), "blocks"),
        (json!({}), "blocks"),
        (json!("/a"), "blocks"),
    ] {
        let (index, named, why) = block_refusal(block);
        assert_eq!((index, named.as_str()), (Some(1), field), "{why}");
    }
}

#[test]
fn text_that_is_no_tool_file_is_refused() {
    for text in ["", "{", "{} {}"] {
        assert_eq!(Tool::parse(text).unwrap_err().field, "file");
    }
    let padded = |len: usize| format!("{JUMP}{}", " ".repeat(len - JUMP.len()));
    assert!(Tool::parse(&padded(MAX_BYTES)).is_ok());
    let error = Tool::parse(&padded(MAX_BYTES + 1)).unwrap_err();
    assert_eq!(error.to_string(), "file: is over 16384 bytes");
}

#[test]
fn a_tool_that_fits_is_written_within_the_limit() {
    let mut tool = every_kind();
    let compact = Tool::from_value(tool.clone()).unwrap();
    let room = MAX_BYTES - serde_json::to_string(&compact).unwrap().len();
    tool["game"] = json!("g".repeat(room + 1));
    let tool = Tool::from_value(tool).unwrap();
    let written = tool.to_json();
    assert_eq!(written.len(), MAX_BYTES);
    assert!(Tool::parse(&written) == Ok(tool));
}

#[test]
fn the_schema_describes_every_field() {
    let schema = Tool::schema();
    assert_eq!(schema["additionalProperties"], json!(false));
    assert_eq!(schema["required"], json!(["title", "game", "blocks"]));
    let blocks = schema["$defs"]["Block"]["anyOf"].as_array().unwrap();
    let required: Vec<&Value> = blocks.iter().map(|b| &b["required"]).collect();
    let wanted = [
        json!(["slider", "as", "min", "max", "step"]),
        json!(["number", "as"]),
        json!(["toggle"]),
        json!(["choice", "options"]),
    ];
    assert_eq!(required, wanted.iter().collect::<Vec<_>>());
    assert!(
        blocks
            .iter()
            .all(|b| b["additionalProperties"] == json!(false))
    );
    let forms = schema["$defs"]["Form"]["oneOf"].as_array().unwrap();
    let forms: Vec<&Value> = forms.iter().map(|f| &f["const"]).collect();
    assert_eq!(forms, ["int", "fx_raw", "fx_text", "float"]);
    // Decimals are text, never JSON numbers.
    assert_eq!(schema["$defs"]["Dec"]["type"], json!("string"));
}
