//! The `ui` command is served over MCP too, which brings the server to fourteen tools.

use rmcp::ServiceExt;
use rmcp::transport::TokioChildProcess;

#[test]
fn the_mcp_server_lists_fourteen_tools_including_ui() {
    let ui = agent::Command::Ui {
        session: "s1".into(),
        env: None,
    };
    assert!(matches!(ui, agent::Command::Ui { .. }));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp");
        let client = ().serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
        let tools = client.peer().list_all_tools().await.unwrap();
        assert_eq!(tools.len(), 14);
        assert!(tools.iter().any(|t| t.name == "ui"), "no ui tool");
        client.cancel().await.unwrap();
    });
}
