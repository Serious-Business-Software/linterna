//! No tool schema carries a `format` keyword (`uint32` and so on): the TypeScript client's Ajv warns "unknown format
//! uint32 ignored" for each one. The integer bounds that matter stay as `minimum` and `maximum`.

use rmcp::ServiceExt;
use rmcp::transport::TokioChildProcess;
use serde_json::Value;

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

/// Every subschema of `schema`, with its path.
fn subschemas<'a>(path: String, schema: &'a Value, out: &mut Vec<(String, &'a Value)>) {
    out.push((path.clone(), schema));
    let Value::Object(o) = schema else { return };
    for (key, value) in o {
        let at = format!("{path}/{key}");
        if MAPS.contains(&key.as_str()) {
            for (name, sub) in value.as_object().into_iter().flatten() {
                subschemas(format!("{at}/{name}"), sub, out);
            }
        } else if LISTS.contains(&key.as_str()) || (key == "items" && value.is_array()) {
            for (i, sub) in value.as_array().into_iter().flatten().enumerate() {
                subschemas(format!("{at}/{i}"), sub, out);
            }
        } else if ONES.contains(&key.as_str()) {
            subschemas(at, value, out);
        }
    }
}

#[test]
fn no_tool_schema_has_a_format_keyword() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp");
        let client = ().serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
        let tools = client.peer().list_all_tools().await.unwrap();
        let mut checked = 0;
        for tool in &tools {
            let output = tool.output_schema.as_ref().expect("an output schema");
            for (which, schema) in [("input", &*tool.input_schema), ("output", &**output)] {
                let schema = Value::Object(schema.clone());
                let mut all = Vec::new();
                subschemas(String::new(), &schema, &mut all);
                for (path, sub) in all {
                    checked += 1;
                    assert!(
                        sub.get("format").is_none(),
                        "{} {which}: format {} at {path}",
                        tool.name,
                        sub["format"]
                    );
                }
            }
        }
        assert!(checked > 100, "only {checked} subschemas");
        // The step tool's tick count is still bounded below.
        let step = tools.iter().find(|t| t.name == "step").unwrap();
        assert_eq!(step.input_schema["properties"]["ticks"]["minimum"], 0);
        client.cancel().await.unwrap();
    });
}
