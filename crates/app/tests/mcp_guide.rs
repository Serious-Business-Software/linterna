use rmcp::RoleClient;
use rmcp::model::{
    ErrorCode, GetPromptRequestParams, PaginatedRequestParams, ProtocolVersion,
    ReadResourceRequestParams, ResourceContents, Role,
};
use rmcp::service::{ClientLifecycleMode, ClientServiceExt, RunningService, ServiceError};
use rmcp::transport::TokioChildProcess;
use std::path::Path;
use std::time::Duration;

const GUIDE_URI: &str = "linterna://docs/agent-interface";
const START_PROMPT: &str = "getting-started";

type Session = RunningService<RoleClient, ()>;

fn with_server<F: Future<Output = ()>>(body: impl Fn(Session) -> F) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let modern = ProtocolVersion::V_2026_07_28;
            let lifecycles = [
                ClientLifecycleMode::Initialize,
                ClientLifecycleMode::Discover {
                    preferred_versions: vec![modern.clone()],
                },
            ];
            for lifecycle in lifecycles {
                let discovered = matches!(lifecycle, ClientLifecycleMode::Discover { .. });
                tokio::time::timeout(Duration::from_secs(30), async {
                    let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_linterna"));
                    cmd.arg("mcp").current_dir(std::env::temp_dir());
                    let transport = TokioChildProcess::new(cmd).unwrap();
                    let client = ().serve_with_lifecycle(transport, lifecycle).await.unwrap();
                    assert_eq!(
                        client.peer_info().unwrap().protocol_version == modern,
                        discovered
                    );
                    body(client).await;
                })
                .await
                .expect("MCP server answered and shut down");
            }
        });
}

fn assert_rpc_error(error: ServiceError, expected: ErrorCode) {
    let ServiceError::McpError(error) = error else {
        panic!("expected a JSON-RPC error, got {error}");
    };
    assert_eq!(error.code, expected, "{error}");
}

#[test]
fn the_mcp_server_lists_and_returns_the_embedded_agent_guide() {
    with_server(|client| async move {
        let capabilities = &client.peer_info().unwrap().capabilities;
        let resources = capabilities
            .resources
            .as_ref()
            .expect("resources capability");
        assert_ne!(resources.subscribe, Some(true));
        assert_ne!(resources.list_changed, Some(true));
        assert!(capabilities.tools.is_some());

        let listed = client.list_resources(None).await.unwrap();
        assert!(listed.next_cursor.is_none());
        let [guide] = listed.resources.as_slice() else {
            panic!("expected one resource, got {:?}", listed.resources);
        };
        assert_eq!(guide.uri, GUIDE_URI);
        assert_eq!(guide.mime_type.as_deref(), Some("text/markdown"));

        let expected = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/AGENT-INTERFACE.md"),
        )
        .unwrap();
        assert_eq!(guide.size, Some(expected.len() as u64));
        let read = client
            .read_resource(ReadResourceRequestParams::new(&guide.uri))
            .await
            .unwrap();
        assert_eq!(
            read.contents,
            vec![ResourceContents::text(expected, GUIDE_URI).with_mime_type("text/markdown")]
        );
        assert!(
            client
                .list_resource_templates(None)
                .await
                .unwrap()
                .resource_templates
                .is_empty()
        );
        client.cancel().await.unwrap();
    });
}

#[test]
fn the_mcp_server_lists_and_returns_a_startup_prompt() {
    with_server(|client| async move {
        let capabilities = &client.peer_info().unwrap().capabilities;
        let prompts = capabilities.prompts.as_ref().expect("prompts capability");
        assert_ne!(prompts.list_changed, Some(true));

        let listed = client.list_prompts(None).await.unwrap();
        assert!(listed.next_cursor.is_none());
        let [prompt] = listed.prompts.as_slice() else {
            panic!("expected one prompt, got {:?}", listed.prompts);
        };
        assert_eq!(prompt.name, START_PROMPT);
        assert!(prompt.arguments.as_ref().is_none_or(Vec::is_empty));

        let chosen = client
            .get_prompt(GetPromptRequestParams::new(&prompt.name))
            .await
            .unwrap();
        assert_eq!(chosen.description, prompt.description);
        let [message] = chosen.messages.as_slice() else {
            panic!("expected one prompt message, got {:?}", chosen.messages);
        };
        assert_eq!(message.role, Role::User);
        let text = &message.content.as_text().expect("text prompt").text;
        for command in ["`games`", "`schema`", "`open`"] {
            assert!(text.contains(command), "missing {command} in {text}");
        }
        client.cancel().await.unwrap();
    });
}

#[test]
fn unknown_resources_prompts_and_cursors_return_protocol_errors() {
    with_server(|client| async move {
        let unknown_resource =
            if client.peer_info().unwrap().protocol_version == ProtocolVersion::V_2026_07_28 {
                ErrorCode::INVALID_PARAMS
            } else {
                ErrorCode::RESOURCE_NOT_FOUND
            };
        for uri in ["linterna://docs/missing", "file:///example.txt"] {
            let error = client
                .read_resource(ReadResourceRequestParams::new(uri))
                .await
                .unwrap_err();
            assert_rpc_error(error, unknown_resource);
        }

        let error = client
            .get_prompt(GetPromptRequestParams::new("missing"))
            .await
            .unwrap_err();
        assert_rpc_error(error, ErrorCode::INVALID_PARAMS);

        let args = [("game".into(), serde_json::json!("pong"))]
            .into_iter()
            .collect();
        let error = client
            .get_prompt(GetPromptRequestParams::new(START_PROMPT).with_arguments(args))
            .await
            .unwrap_err();
        assert_rpc_error(error, ErrorCode::INVALID_PARAMS);

        let page = PaginatedRequestParams::default().with_cursor(Some("other-page".into()));
        assert_rpc_error(
            client.list_resources(Some(page.clone())).await.unwrap_err(),
            ErrorCode::INVALID_PARAMS,
        );
        assert_rpc_error(
            client.list_prompts(Some(page.clone())).await.unwrap_err(),
            ErrorCode::INVALID_PARAMS,
        );
        assert_rpc_error(
            client
                .list_resource_templates(Some(page))
                .await
                .unwrap_err(),
            ErrorCode::INVALID_PARAMS,
        );
        client.cancel().await.unwrap();
    });
}
