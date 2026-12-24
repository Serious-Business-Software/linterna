//! Conformance test 1 of the on-demand tools contract, the checks: rules 1, 3 and 4 with no config, and rule 2 against one.

use serde_json::{Value, json};
use tools::{Tool, ToolError, check_name};

fn tool(blocks: Value) -> Tool {
    Tool::from_value(json!({"title": "T", "game": "g", "blocks": blocks})).unwrap()
}

fn place(error: ToolError) -> (Option<usize>, String) {
    (error.block, error.field)
}

/// A good slider with some fields replaced.
fn slider(changes: Value) -> Value {
    let mut block = json!({"slider": "/a", "as": "fx_raw", "min": "0", "max": "1", "step": "0.01"});
    for (key, value) in changes.as_object().unwrap() {
        block[key] = value.clone();
    }
    block
}

fn config() -> Value {
    json!({
        "speed": 27525, "speed_max": 5, "on": true, "text": "1.5", "ratio": 0.5, "whole": 16.0,
        "mode": "easy", "list": [1, {"x": 2}], "a/b": 1, "m~n": 2, "nested": {"deep": 3}
    })
}

fn config_refusal(blocks: Value) -> ToolError {
    let tool = tool(blocks);
    assert_eq!(
        tool.check(),
        Ok(()),
        "rule 2 is apart from the checks that need no config"
    );
    tool.check_config(&config()).unwrap_err()
}

#[test]
fn a_tool_has_1_to_32_blocks() {
    let many = |n: usize| {
        tool(Value::Array(
            (0..n).map(|i| json!({"toggle": format!("/{i}")})).collect(),
        ))
    };
    assert_eq!(place(many(0).check().unwrap_err()), (None, "blocks".into()));
    assert_eq!(many(1).check(), Ok(()));
    assert_eq!(many(32).check(), Ok(()));
    assert_eq!(
        place(many(33).check().unwrap_err()),
        (None, "blocks".into())
    );
    // Reading a file checks it as well.
    assert_eq!(
        Tool::parse(&many(33).to_json()),
        Err(many(33).check().unwrap_err())
    );
}

#[test]
fn a_tool_over_16_kib_is_refused_however_it_came() {
    let mut big = tool(json!([{"toggle": "/a"}]));
    big.game = "g".repeat(16 * 1024);
    assert_eq!(place(big.check().unwrap_err()), (None, "file".into()));
}

#[test]
fn names_cannot_form_a_path() {
    for good in ["a", "jump", "jump-2", &"a".repeat(48)] {
        assert_eq!(check_name(good), Ok(()), "{good}");
    }
    for bad in [
        "",
        "2jump",
        "-a",
        "Jump",
        "a_b",
        "a/b",
        "../a",
        "a.b",
        "a ",
        "\u{e9}",
        &"a".repeat(49),
    ] {
        assert_eq!(check_name(bad).unwrap_err().field, "name", "{bad:?}");
    }
}

#[test]
fn texts_are_plain_and_at_most_64_characters() {
    // Characters, not bytes.
    let longest = "\u{e9}".repeat(64);
    for bad in ["x".repeat(65), "two\nlines".into(), "\u{1b}[0m".into()] {
        let mut titled = tool(json!([{"toggle": "/a"}]));
        titled.title = longest.clone();
        assert_eq!(titled.check(), Ok(()));
        titled.title = bad.clone();
        assert_eq!(place(titled.check().unwrap_err()), (None, "title".into()));
        for (block, field) in [
            (slider(json!({"label": bad})), "label"),
            (slider(json!({"unit": bad})), "unit"),
            (json!({"number": "/a", "as": "int", "unit": bad}), "unit"),
            (json!({"toggle": "/a", "label": bad}), "label"),
            (
                json!({"choice": "/a", "label": bad, "options": [1, 2]}),
                "label",
            ),
        ] {
            let error = tool(json!([{"toggle": "/z"}, block])).check().unwrap_err();
            assert_eq!(place(error), (Some(1), field.into()));
        }
    }
    let labelled = slider(json!({"label": longest, "unit": longest}));
    assert_eq!(tool(json!([labelled])).check(), Ok(()));
}

#[test]
fn bad_numbers_name_their_block_and_field() {
    let cases = [
        (json!({"min": "1"}), "max"),
        (json!({"min": "2"}), "max"),
        (json!({"min": "-32769"}), "min"),
        (json!({"max": "32768", "step": "10"}), "max"),
        (json!({"step": "0"}), "step"),
        (json!({"step": "-0.01"}), "step"),
        (json!({"step": "2"}), "step"),
        (json!({"step": "0.00009"}), "step"),
        (json!({"max": "0.001", "step": "0.00001"}), "step"),
        (json!({"scale": 0}), "scale"),
        (json!({"scale": 1_000_001}), "scale"),
    ];
    for (changes, field) in cases {
        let error = tool(json!([{"toggle": "/z"}, slider(changes.clone())]))
            .check()
            .unwrap_err();
        assert_eq!(place(error), (Some(1), field.into()), "{changes}");
        // A number block is held to the same bounds, but has no count of steps to limit.
        let mut number = slider(changes.clone());
        let fields = number.as_object_mut().unwrap();
        let pointer = fields.remove("slider").unwrap();
        fields.insert("number".into(), pointer);
        let found = tool(json!([number])).check();
        let steps_only =
            field == "step" && !["0", "-0.01"].contains(&changes["step"].as_str().unwrap());
        match steps_only {
            true => assert_eq!(found, Ok(()), "{changes}"),
            false => assert_eq!(
                place(found.unwrap_err()),
                (Some(0), field.into()),
                "{changes}"
            ),
        }
    }
    let error = tool(json!([slider(json!({"min": "1"}))]))
        .check()
        .unwrap_err();
    assert_eq!(error.to_string(), "block 0, max: must be more than min");
    assert_eq!(
        tool(json!([{"number": "/a", "as": "float", "max": "3"}])).check(),
        Ok(())
    );
}

#[test]
fn a_block_gives_its_pointer_units_and_steps() {
    let tool = tool(json!([
        slider(json!({"scale": 60, "max": "600", "step": "0.5"})),
        {"number": "/b", "as": "fx_raw"},
        {"toggle": "/c"},
        {"choice": "/d", "options": [1, 2]}
    ]));
    let told: Vec<_> = tool
        .blocks
        .iter()
        .map(|b| (b.kind(), b.pointer()))
        .collect();
    assert_eq!(
        told,
        [
            ("slider", "/a"),
            ("number", "/b"),
            ("toggle", "/c"),
            ("choice", "/d")
        ]
    );
    assert_eq!(tool.blocks[0].steps().unwrap().value(180), json!(98304));
    assert_eq!(
        tool.blocks[1].units().unwrap().show(&json!(98304)).unwrap(),
        "1.5"
    );
    assert!(tool.blocks[1].steps().is_none() && tool.blocks[2].units().is_none());
}

#[test]
fn a_tool_that_fits_the_config_is_taken() {
    let good = tool(json!([
        {"slider": "/speed", "as": "fx_raw", "min": "0.1", "max": "0.2", "step": "0.01"},
        // Not an ancestor of the next one: names that only start the same.
        {"number": "/speed_max", "as": "int"},
        {"toggle": "/on"},
        {"number": "/text", "as": "fx_text"},
        {"number": "/ratio", "as": "float"},
        {"choice": "/whole", "options": [8, 16]},
        {"choice": "/mode", "options": ["easy", "hard"]},
        {"number": "/list/0", "as": "int"},
        {"choice": "/list/1", "options": [{"x": 2.0}, {"x": 3}]},
        {"number": "/a~1b", "as": "int"},
        {"number": "/m~0n", "as": "int"},
        {"number": "/nested/deep", "as": "float"}
    ]));
    assert_eq!(good.check(), Ok(()));
    assert_eq!(good.check_config(&config()), Ok(()));
}

#[test]
fn pointers_resolve_and_do_not_overlap() {
    for bad in [
        "speed",
        "/none",
        "/list/2",
        "/list/00",
        "/list/-",
        "/nested/deep/x",
        "/m~n",
        "/a~",
        "/",
        "/a/b",
    ] {
        let error = config_refusal(json!([{"toggle": "/on"}, {"number": bad, "as": "int"}]));
        assert_eq!(place(error), (Some(1), "number".into()), "{bad}");
    }
    let whole_list = json!({"choice": "/list", "options": [[1, {"x": 2}], []]});
    for (first, second, field) in [
        (
            json!({"toggle": "/on"}),
            json!({"choice": "/on", "options": [true, false]}),
            "choice",
        ),
        (
            whole_list.clone(),
            json!({"number": "/list/0", "as": "int"}),
            "number",
        ),
        (
            json!({"number": "/list/1/x", "as": "int"}),
            whole_list,
            "choice",
        ),
        (
            json!({"toggle": "/on"}),
            json!({"choice": "", "options": [config(), 0]}),
            "choice",
        ),
    ] {
        let error = config_refusal(json!([first, second]));
        assert!(
            error.why.contains("overlaps") && error.why.contains("block 0"),
            "{error}"
        );
        assert_eq!(place(error), (Some(1), field.into()));
    }
}

#[test]
fn the_value_must_fit_the_block() {
    let slider = |at: &str, form: &str| json!({"slider": at, "as": form, "min": "0", "max": "1", "step": "0.5"});
    let cases = [
        (json!({"toggle": "/speed"}), "toggle"),
        (json!({"toggle": "/mode"}), "toggle"),
        (slider("/ratio", "fx_raw"), "slider"),
        (slider("/speed", "fx_text"), "slider"),
        (slider("/mode", "fx_text"), "slider"),
        (slider("/text", "float"), "slider"),
        (slider("/nested", "float"), "slider"),
        (json!({"number": "/on", "as": "int"}), "number"),
        (json!({"number": "/whole", "as": "int"}), "number"),
        (
            json!({"choice": "/mode", "options": ["hard", "Easy"]}),
            "choice",
        ),
        (json!({"choice": "/mode", "options": ["easy"]}), "options"),
        (
            json!({"choice": "/mode", "options": ["easy", "hard", "easy"]}),
            "options",
        ),
        (
            json!({"choice": "/whole", "options": [16, 16.0]}),
            "options",
        ),
    ];
    for (block, field) in cases {
        let error = config_refusal(json!([{"toggle": "/on"}, block]));
        assert_eq!(place(error), (Some(1), field.into()), "{block}");
    }
    let options = |n: u32| json!([{"choice": "/speed_max", "options": (0..n).collect::<Vec<_>>()}]);
    assert_eq!(tool(options(32)).check_config(&config()), Ok(()));
    assert_eq!(
        place(config_refusal(options(33))),
        (Some(0), "options".into())
    );
}
