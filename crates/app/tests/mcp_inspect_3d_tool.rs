use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use serde_json::json;

#[test]
fn mcp_server_serves_inspect_3d_tool() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp");
        let client = ().serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
        let tools = client.peer().list_all_tools().await.unwrap();
        assert!(
            tools.iter().any(|t| t.name == "inspect_3d"),
            "no inspect_3d tool"
        );
        let open_args = json!({"game": "pong", "seed": 1}).as_object().cloned();
        let open_res = client
            .peer()
            .call_tool(CallToolRequestParams::new("open").with_arguments(open_args.unwrap()))
            .await
            .unwrap();
        assert_ne!(open_res.is_error, Some(true));
        let insp_args = json!({"session": "s1", "pixels": [[10, 10]], "targets": [1]})
            .as_object()
            .cloned()
            .unwrap();
        let insp_res = client
            .peer()
            .call_tool(CallToolRequestParams::new("inspect_3d").with_arguments(insp_args))
            .await
            .unwrap();
        assert_ne!(insp_res.is_error, Some(true));
        let sc = insp_res.structured_content.expect("structured_content");
        assert_eq!(sc["response"], "inspected_3d");
        assert_eq!(sc["has_3d"], false);
        client.cancel().await.unwrap();
    });
}
