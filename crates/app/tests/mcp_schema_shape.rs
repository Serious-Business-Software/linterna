//! Every tool schema must be one the official TypeScript MCP client accepts: an object at the root, and no boolean
//! subschema anywhere (it requires every property schema to be an object). Each schema's `$defs` holds only what it
//! references.

use rmcp::ServiceExt;
use rmcp::transport::TokioChildProcess;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// Keywords whose value is a map of subschemas, one subschema, or a list of subschemas.
const MAPS: [&str; 4] = ["properties", "patternProperties", "$defs", "definitions"];
const ONES: [&str; 11] = [
    "items",
    "additionalProperties",
    "not",
    "contains",
    "propertyNames",
    "if",
    "then",
    "else",
    "unevaluatedProperties",
    "unevaluatedItems",
    "additionalItems",
];
const LISTS: [&str; 4] = ["allOf", "anyOf", "oneOf", "prefixItems"];

/// Calls `visit(path, subschema)` on `schema` and every subschema in it.
fn walk(path: &str, schema: &Value, visit: &mut dyn FnMut(&str, &Value)) {
    visit(path, schema);
    let Value::Object(o) = schema else { return };
    for (key, value) in o {
        let at = format!("{path}/{key}");
        if MAPS.contains(&key.as_str()) {
            for (name, sub) in value.as_object().into_iter().flatten() {
                walk(&format!("{at}/{name}"), sub, visit);
            }
        } else if LISTS.contains(&key.as_str()) || (key == "items" && value.is_array()) {
            for (i, sub) in value.as_array().into_iter().flatten().enumerate() {
                walk(&format!("{at}/{i}"), sub, visit);
            }
        } else if ONES.contains(&key.as_str()) {
            walk(&at, value, visit);
        }
    }
}

/// The `$defs` names referenced anywhere in `value`.
fn refs(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(o) => {
            if let Some(Value::String(r)) = o.get("$ref") {
                out.insert(r.trim_start_matches("#/$defs/").to_string());
            }
            o.values().for_each(|v| refs(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| refs(v, out)),
        _ => {}
    }
}

fn check(tool: &str, which: &str, schema: &Map<String, Value>) {
    let schema = Value::Object(schema.clone());
    assert_eq!(schema["type"], "object", "{tool} {which}: {schema}");
    walk("", &schema, &mut |path, sub| {
        assert!(
            !sub.is_boolean(),
            "{tool} {which}: boolean subschema at {path}"
        );
    });
    let defs: BTreeSet<String> = schema["$defs"]
        .as_object()
        .map(|d| d.keys().cloned().collect())
        .unwrap_or_default();
    let mut used = BTreeSet::new();
    refs(&schema, &mut used);
    assert!(
        used.is_subset(&defs),
        "{tool} {which}: {used:?} not all in {defs:?}"
    );
    let mut outside = schema.clone();
    outside.as_object_mut().unwrap().remove("$defs");
    let mut reached = BTreeSet::new();
    refs(&outside, &mut reached);
    loop {
        let before = reached.len();
        for name in reached.clone() {
            refs(&schema["$defs"][&name], &mut reached);
        }
        if reached.len() == before {
            break;
        }
    }
    assert_eq!(reached, defs, "{tool} {which}: unreferenced $defs");
}

#[test]
fn every_tool_schema_is_an_object_with_no_boolean_subschema() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp");
        let client = ().serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
        let tools = client.peer().list_all_tools().await.unwrap();
        assert_eq!(tools.len(), 13);
        for tool in &tools {
            check(&tool.name, "input", &tool.input_schema);
            let output = tool.output_schema.as_ref().expect("an output schema");
            check(&tool.name, "output", output);
        }
        client.cancel().await.unwrap();
    });
}
