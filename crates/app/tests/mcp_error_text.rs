//! A tool error's text starts with its error code, because some clients show agents only the text; the structured
//! content is unchanged.

use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::RunningService;
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};

type Session = RunningService<RoleClient, ()>;

fn with_server<F: Future<Output = ()>>(body: impl FnOnce(Session) -> F) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
        cmd.arg("mcp");
        let transport = TokioChildProcess::new(cmd).unwrap();
        body(().serve(transport).await.unwrap()).await;
    });
}

async fn call(client: &Session, name: &'static str, args: Value) -> CallToolResult {
    let Value::Object(args) = args else {
        panic!("arguments must be an object");
    };
    client
        .peer()
        .call_tool(CallToolRequestParams::new(name).with_arguments(args))
        .await
        .unwrap()
}

#[test]
fn a_tool_error_names_its_code_in_the_text_and_keeps_the_structured_content() {
    with_server(|client| async move {
        let opened = call(&client, "open", json!({"game": "pong", "seed": 1})).await;
        assert_eq!(opened.is_error, Some(false));
        let missing = call(&client, "hash", json!({"session": "s99"})).await;
        assert_eq!(missing.is_error, Some(true));
        let text = missing.content[0].as_text().unwrap().text.clone();
        assert_eq!(
            text,
            r#"unknown_session: unknown session "s99" (valid: s1)"#
        );
        assert_eq!(
            missing.structured_content.unwrap(),
            json!({"code": "unknown_session", "message": "unknown session \"s99\"", "valid": ["s1"]})
        );
        let game = call(&client, "open", json!({"game": "nope", "seed": 1})).await;
        let text = game.content[0].as_text().unwrap().text.clone();
        assert!(
            text.starts_with("unknown_game: unknown game \"nope\""),
            "{text}"
        );
        client.cancel().await.unwrap();
    });
}
