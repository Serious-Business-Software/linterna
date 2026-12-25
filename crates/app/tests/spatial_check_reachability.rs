use agent::{Engine, NoProgress, Response, parse_command};
use serde_json::json;

#[test]
fn spatial_check_reachability_detects_blocked_3d_doorway() {
    let mut engine = Engine::new(app::registry::agent_registry_with_previews());
    let Response::Opened { session, .. } = engine
        .execute(
            parse_command(&json!({"command": "open", "game": "arena_3d", "seed": 1}).to_string())
                .unwrap(),
            &NoProgress,
        )
        .unwrap()
    else {
        panic!("expected Opened")
    };

    let query = |s: &str, e: &mut Engine| -> (bool, Vec<agent::spatial3d::SpatialFinding3d>) {
        let cmd = json!({
            "command": "spatial_check",
            "session": s,
            "checks": [{"kind": "reachability", "from_landmark": "player_spawn", "to_landmark": "exit"}]
        });
        match e
            .execute(parse_command(&cmd.to_string()).unwrap(), &NoProgress)
            .unwrap()
        {
            Response::SpatialChecked { ok, findings, .. } => (ok, findings),
            other => panic!("unexpected {other:?}"),
        }
    };
    let (open_ok, open_findings) = query(&session, &mut engine);
    assert!(
        open_ok,
        "expected open doorway reachable: {open_findings:?}"
    );

    let Response::Opened {
        session: blocked, ..
    } = engine
        .execute(
            parse_command(
                &json!({
                    "command": "open", "game": "arena_3d", "seed": 1,
                    "sets": ["/scene/nodes/door_blocker/pos/1=\"0.5\""]
                })
                .to_string(),
            )
            .unwrap(),
            &NoProgress,
        )
        .unwrap()
    else {
        panic!("expected Opened")
    };
    let (blocked_ok, blocked_findings) = query(&blocked, &mut engine);
    assert!(
        !blocked_ok,
        "expected closed door_blocker to fail reachability"
    );
    assert_eq!(blocked_findings.len(), 1);
    assert_eq!(blocked_findings[0].kind, "reachability");
    assert!(blocked_findings[0].message.contains("player_spawn"));
    assert!(blocked_findings[0].message.contains("exit"));
    assert!(blocked_findings[0].message.contains("nearest reachable"));
}
