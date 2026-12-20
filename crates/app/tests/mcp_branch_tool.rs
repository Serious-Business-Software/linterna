//! RB contract test 11 (MCP part): the server lists a `branch` tool whose output schema carries the report's fields,
//! flattened into the `branched` answer.

use rmcp::ServiceExt;
use rmcp::transport::TokioChildProcess;

#[test]
fn the_branch_tool_answers_with_the_whole_report() {
    let branch = agent::branch::BranchSpec::default();
    assert_eq!(branch.at, 0);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp");
        let client = ().serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
        let tools = client.peer().list_all_tools().await.unwrap();
        client.cancel().await.unwrap();
        let tool = tools
            .iter()
            .find(|t| t.name == "branch")
            .expect("a branch tool");
        let input = tool.input_schema["properties"].as_object().unwrap();
        for field in [
            "path",
            "session",
            "sets",
            "at",
            "inputs",
            "watch",
            "ignore_initial",
            "keep",
        ] {
            assert!(input.contains_key(field), "input has no {field}");
        }
        let output = tool.output_schema.as_ref().expect("an output schema");
        let properties = output["properties"].as_object().unwrap();
        for field in [
            "first_divergence",
            "base_diverged",
            "diffs",
            "base_hash",
            "until",
            "session",
        ] {
            assert!(
                properties.contains_key(field),
                "output has no {field}: {properties:?}"
            );
        }
    });
}
