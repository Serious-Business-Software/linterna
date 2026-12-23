use rmcp::ServiceExt;
use rmcp::model::CallToolRequestParams;
use rmcp::transport::TokioChildProcess;
use serde_json::json;

#[test]
fn mcp_server_serves_spatial_check_tool() {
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
            tools.iter().any(|t| t.name == "spatial_check"),
            "no spatial_check tool"
        );
        let open_args = json!({"game": "pong", "seed": 1}).as_object().cloned();
        let open_res = client
            .peer()
            .call_tool(CallToolRequestParams::new("open").with_arguments(open_args.unwrap()))
            .await
            .unwrap();
        assert_ne!(open_res.is_error, Some(true));
        let sc_args = json!({"session": "s1"}).as_object().cloned().unwrap();
        let sc_res = client
            .peer()
            .call_tool(CallToolRequestParams::new("spatial_check").with_arguments(sc_args))
            .await
            .unwrap();
        assert_ne!(sc_res.is_error, Some(true));
        let sc = sc_res.structured_content.expect("structured_content");
        assert_eq!(sc["response"], "spatial_checked");
        assert_eq!(sc["has_3d"], false);
        assert_eq!(sc["ok"], true);
        client.cancel().await.unwrap();
    });
}
