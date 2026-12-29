use agent::{Engine, ErrorCode, NoProgress, Response, parse_command};
use serde_json::{Value, json};

fn arena() -> (Engine, String) {
    let mut engine = Engine::new(app::registry::agent_registry_with_previews());
    let open =
        parse_command(&json!({"command":"open","game":"arena_3d","seed":1}).to_string()).unwrap();
    let Response::Opened { session, .. } = engine.execute(open, &NoProgress).unwrap() else {
        panic!("expected an open arena");
    };
    (engine, session)
}

fn sized(height: f32, radius: f32, from: &str, to: &str) -> Value {
    json!({
        "kind": "reachability_with_size",
        "from_landmark": from,
        "to_landmark": to,
        "height": height,
        "radius": radius,
    })
}

#[test]
fn reachability_checks_each_character_size_against_the_same_doorway() {
    let (mut engine, session) = arena();
    let check = json!({
        "command":"spatial_check",
        "session":session,
        "checks":[
            {"kind":"reachability","from_landmark":"player_spawn","to_landmark":"exit"},
            sized(5.0, 0.4, "player_spawn", "exit"),
            sized(1.8, 3.0, "player_spawn", "exit"),
            sized(16.0, 16.0, "player_spawn", "exit"),
            sized(1.8, 0.4, "player_spawn", "exit")
        ]
    });
    let cmd = parse_command(&check.to_string()).expect("accept custom character sizes");
    let Response::SpatialChecked { ok, findings, .. } = engine.execute(cmd, &NoProgress).unwrap()
    else {
        panic!("expected a spatial check");
    };
    assert!(!ok);
    assert_eq!(findings.len(), 3, "{findings:?}");
    assert!(
        findings
            .iter()
            .all(|finding| finding.kind == "reachability_with_size")
    );
    assert!(
        findings[0].message.contains("height 5, radius 0.4"),
        "{findings:?}"
    );
    assert!(
        findings[1].message.contains("height 1.8, radius 3"),
        "{findings:?}"
    );
    assert!(
        findings[2]
            .message
            .contains("not near any navigation polygon"),
        "{findings:?}"
    );
}

#[test]
fn reachability_refuses_invalid_character_sizes() {
    let (mut engine, session) = arena();
    for (height, radius, field) in [
        (0.0, 0.4, "height"),
        (1.8, -1.0, "radius"),
        (32768.0, 0.4, "height"),
        (1.8, 1e-8, "radius"),
    ] {
        let check = json!({
            "command":"spatial_check",
            "session":session,
            "checks":[sized(height, radius, "player_spawn", "exit")]
        });
        let err = engine
            .execute(parse_command(&check.to_string()).unwrap(), &NoProgress)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::BadInputs);
        assert!(err.message.contains(field), "{err}");
    }
}
