//! OP-9b: `online_status` reports idle before a start and the match's phase as JSON after, and `start_online`'s
//! checks refuse an unknown game, a bad relay, a bad name, a bad action and a malformed code before connecting.

use netplay::online::OnlinePhase;
use web::online::{OnlineAction, OnlineView, plan_start, status_json};

fn parsed(json: &str) -> serde_json::Value {
    serde_json::from_str(json).expect("online_status is JSON")
}

#[test]
fn online_status_is_idle_before_a_start() {
    let status = parsed(&web::online_status());
    assert_eq!(status["phase"], "idle");
    assert_eq!(status["code"], serde_json::Value::Null);
    assert_eq!(status["tick"], serde_json::Value::Null);
    assert_eq!(status["ended"], serde_json::Value::Null);
}

#[test]
fn the_status_names_the_phase_the_code_and_why_it_ended() {
    let waiting = OnlineView {
        phase: Some(OnlinePhase::Waiting {
            code: "K7MQ2X".into(),
        }),
        ..OnlineView::default()
    };
    let status = parsed(&status_json(&waiting));
    assert_eq!(status["phase"], "waiting");
    assert_eq!(status["code"], "K7MQ2X");
    let playing = OnlineView {
        phase: Some(OnlinePhase::Playing),
        tick: Some(120),
        confirmed: Some(117),
        rtt_ms: Some(48),
        delay: Some(2),
        rollback_depth: 3,
    };
    let status = parsed(&status_json(&playing));
    assert_eq!(status["phase"], "playing");
    assert_eq!(status["tick"], 120);
    assert_eq!(status["confirmed"], 117);
    assert_eq!(status["rtt_ms"], 48);
    assert_eq!(status["delay"], 2);
    assert_eq!(status["rollback_depth"], 3);
    let why = "closed by the relay (code 4000: \"bye\"\n\u{1})";
    let ended = OnlineView {
        phase: Some(OnlinePhase::Ended(why.into())),
        ..OnlineView::default()
    };
    let status = parsed(&status_json(&ended));
    assert_eq!(status["phase"], "ended");
    assert_eq!(status["ended"], why);
}

#[test]
fn start_online_checks_its_arguments_before_connecting() {
    let relay = "ws://127.0.0.1:9300";
    let refused = [
        ("lantern", relay, "Ada", "host", "", "does not play online"),
        ("nope", relay, "Ada", "host", "", "does not play online"),
        (
            "pong",
            "http://relay.example",
            "Ada",
            "host",
            "",
            "ws:// or wss://",
        ),
        ("pong", relay, "", "host", "", "name"),
        ("pong", relay, "A\u{7}da", "host", "", "name"),
        ("pong", relay, "Ada", "watch", "", "action"),
        ("pong", relay, "Ada", "join", "K7MQ2", "not a join code"),
        ("pong", relay, "Ada", "join", "../../x", "not a join code"),
    ];
    for (game, url, name, action, code, needle) in refused {
        let err = plan_start(game, url, name, action, code).unwrap_err();
        assert!(
            err.contains(needle),
            "{game} {url} {name:?} {action} {code}: {err}"
        );
    }
    let host = plan_start("pong", relay, "Ada", "host", "").unwrap();
    assert_eq!(host.action, OnlineAction::Host);
    assert_eq!(host.lobby_url, relay);
    let join = plan_start("pong", "wss://relay.example", "Bo", "join", "k7m-q2x").unwrap();
    assert_eq!(join.action, OnlineAction::Join("K7MQ2X".into()));
    assert_eq!(join.name, "Bo");
}
