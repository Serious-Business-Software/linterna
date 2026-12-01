//! Clients such as the official TypeScript MCP SDK validate `structuredContent` against the tool's output schema,
//! errors included. Every tool's success and its error must both conform.

use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use serde_json::{Value, json};
use std::path::PathBuf;

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The JSON type names `value` has (an integer is also a number).
fn types(value: &Value) -> &'static [&'static str] {
    match value {
        Value::Null => &["null"],
        Value::Bool(_) => &["boolean"],
        Value::Number(n) if n.is_i64() || n.is_u64() => &["integer", "number"],
        Value::Number(_) => &["number"],
        Value::String(_) => &["string"],
        Value::Array(_) => &["array"],
        Value::Object(_) => &["object"],
    }
}

/// A minimal JSON Schema check covering what schemars writes: `$ref`, `type`, `const`, `enum`, `properties`,
/// `required`, `items`, `minItems`, `maxItems`, `anyOf`, `oneOf`, `allOf` and `not`. Returns the first problem.
fn validate(root: &Value, schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    let fail = |what: String| Err(format!("{at}: {what}"));
    let Value::Object(s) = schema else {
        return match schema {
            Value::Bool(false) => fail("matches the false schema".into()),
            _ => Ok(()),
        };
    };
    if let Some(Value::String(r)) = s.get("$ref") {
        let name = r.trim_start_matches("#/$defs/");
        let target = root["$defs"]
            .get(name)
            .ok_or(format!("{at}: unresolved {r}"))?;
        validate(root, target, value, at)?;
    }
    let have = types(value);
    match s.get("type") {
        Some(Value::String(t)) if !have.contains(&t.as_str()) => return fail(format!("not {t}")),
        Some(Value::Array(ts)) if !ts.iter().any(|t| have.contains(&t.as_str().unwrap_or(""))) => {
            return fail(format!("none of {ts:?}"));
        }
        _ => {}
    }
    if let Some(c) = s.get("const").filter(|c| *c != value) {
        return fail(format!("{value} is not {c}"));
    }
    if let Some(Value::Array(e)) = s.get("enum")
        && !e.contains(value)
    {
        return fail(format!("{value} not in {e:?}"));
    }
    if let Value::Object(o) = value {
        for (key, sub) in s
            .get("properties")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if let Some(v) = o.get(key) {
                validate(root, sub, v, &format!("{at}/{key}"))?;
            }
        }
        for key in s
            .get("required")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !o.contains_key(key.as_str().unwrap_or("")) {
                return fail(format!("missing {key}"));
            }
        }
    }
    if let Value::Array(items) = value {
        let len = items.len() as u64;
        if s.get("minItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| len < m)
            || s.get("maxItems")
                .and_then(Value::as_u64)
                .is_some_and(|m| len > m)
        {
            return fail(format!("{len} items is out of range"));
        }
        if let Some(sub) = s.get("items").filter(|i| !i.is_array()) {
            for (i, v) in items.iter().enumerate() {
                validate(root, sub, v, &format!("{at}/{i}"))?;
            }
        }
    }
    let branches = |key: &str| {
        s.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    for sub in branches("allOf") {
        validate(root, &sub, value, at)?;
    }
    let passing = |key: &str| {
        (branches(key).iter())
            .filter(|sub| validate(root, sub, value, at).is_ok())
            .count()
    };
    if s.contains_key("anyOf") && passing("anyOf") == 0 {
        return fail("matches no anyOf branch".into());
    }
    if s.contains_key("oneOf") && passing("oneOf") != 1 {
        return fail("does not match exactly one oneOf branch".into());
    }
    if let Some(not) = s.get("not")
        && validate(root, not, value, at).is_ok()
    {
        return fail("matches a not schema".into());
    }
    Ok(())
}

#[test]
fn the_validator_rejects_what_it_should() {
    let schema = json!({"type": "object", "$defs": {"N": {"type": "integer"}},
        "properties": {"n": {"$ref": "#/$defs/N"}, "t": {"const": "a"}},
        "anyOf": [{"required": ["n"]}, {"required": ["e"]}]});
    assert!(validate(&schema, &schema, &json!({"n": 1, "t": "a"}), "").is_ok());
    assert!(validate(&schema, &schema, &json!({"e": 1}), "").is_ok());
    for bad in [
        json!({"n": "x"}),
        json!({"t": "a"}),
        json!({"n": 1, "t": "b"}),
        json!(3),
    ] {
        assert!(validate(&schema, &schema, &bad, "").is_err(), "{bad}");
    }
}

#[test]
fn every_tool_success_and_error_conforms_to_its_output_schema() {
    let root = std::env::temp_dir().join(format!("linterna-conform-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let root = ScratchDir(root.canonicalize().unwrap());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp").arg("--root").arg(&root.0);
        let client = ().serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
        let tools = client.peer().list_all_tools().await.unwrap();
        let s99 = json!({"session": "s99"});
        let calls: [(&str, Value, Option<Value>); 13] = [
            ("games", json!({}), None),
            (
                "schema",
                json!({"game": "pong"}),
                Some(json!({"game": "chess"})),
            ),
            (
                "open",
                json!({"game": "pong", "seed": 1}),
                Some(json!({"game": "chess", "seed": 1})),
            ),
            (
                "step",
                json!({"session": "s1", "ticks": 10}),
                Some(json!({"session": "s99", "ticks": 1})),
            ),
            (
                "seek",
                json!({"session": "s1", "tick": 5}),
                Some(json!({"session": "s99", "tick": 1})),
            ),
            (
                "state",
                json!({"session": "s1", "pointer": "/scores"}),
                Some(s99.clone()),
            ),
            (
                "capture",
                json!({"session": "s1", "size": [64, 36]}),
                Some(json!({"session": "s99", "size": [8, 8]})),
            ),
            ("hash", json!({"session": "s1"}), Some(s99.clone())),
            ("fork", json!({"session": "s1"}), Some(s99.clone())),
            (
                "save",
                json!({"session": "s1", "path": "s1.json"}),
                Some(json!({"session": "s99", "path": "x.json"})),
            ),
            (
                "load",
                json!({"path": "s1.json"}),
                Some(json!({"path": "missing.json"})),
            ),
            (
                "verify",
                json!({"path": "s1.json"}),
                Some(json!({"path": "missing.json"})),
            ),
            ("close", json!({"session": "s2"}), Some(s99)),
        ];
        for (name, good, bad) in calls {
            let tool = tools.iter().find(|t| t.name == name).unwrap();
            let schema = Value::Object((**tool.output_schema.as_ref().unwrap()).clone());
            let call = |args: Value| {
                let Value::Object(args) = args else {
                    panic!("arguments must be an object")
                };
                client
                    .peer()
                    .call_tool(CallToolRequestParams::new(name).with_arguments(args))
            };
            let result = call(good).await.unwrap();
            assert_eq!(result.is_error, Some(false), "{name}: {result:?}");
            let value = result.structured_content.unwrap();
            validate(&schema, &schema, &value, name).unwrap_or_else(|e| panic!("{e}: {value}"));
            // `games` cannot fail, so it is checked with an error like any other.
            let error = match bad {
                Some(args) => {
                    let result = call(args).await.unwrap();
                    assert_eq!(result.is_error, Some(true), "{name}: {result:?}");
                    result.structured_content.unwrap()
                }
                None => json!({"code": "io", "message": "x", "valid": []}),
            };
            validate(&schema, &schema, &error, name).unwrap_or_else(|e| panic!("{e}: {error}"));
        }
        client.cancel().await.unwrap();
    });
}
