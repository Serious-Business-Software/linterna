use agent::{Command, Engine, ErrorCode, NoProgress, Registry, Response, entry, parse_command};
use game::replay::GameReplay;
use pong::Pong;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(label: &str) -> ScratchDir {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "linterna-save-compact-{}-{nanos}-{n}-{label}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

fn engine_with_root(root: &Path) -> Engine {
    Engine::with_root(
        Registry {
            entries: vec![entry::<Pong>(include_str!("../../pong/pong.json"), "Pong")],
        },
        root,
    )
    .unwrap()
}

fn exec(e: &mut Engine, json: &str) -> Response {
    let cmd = parse_command(json).unwrap_or_else(|err| panic!("{json}: {err}"));
    e.execute(cmd, &NoProgress)
        .unwrap_or_else(|err| panic!("{json}: {err}"))
}

#[test]
fn compact_save_writes_single_line_smaller_json_that_loads_and_verifies() {
    let dir = scratch("roundtrip");
    let mut e = engine_with_root(&dir.0);

    let Response::Opened { session, .. } =
        exec(&mut e, r#"{"command":"open","game":"pong","seed":1}"#)
    else {
        panic!("expected Opened");
    };
    let Response::Stepped {
        tick: mid_tick,
        hash: mid_hash,
        ..
    } = exec(
        &mut e,
        &format!(
            r#"{{"command":"step","session":"{session}","ticks":150,"inputs":{{"players":[{{"axis":[0,1]}}]}}}}"#
        ),
    )
    else {
        panic!("expected Stepped");
    };
    let Response::Stepped {
        tick: end_tick,
        hash: end_hash,
        ..
    } = exec(
        &mut e,
        &format!(
            r#"{{"command":"step","session":"{session}","ticks":150,"inputs":{{"players":[{{"axis":[0,-1]}}]}}}}"#
        ),
    )
    else {
        panic!("expected Stepped");
    };
    assert_eq!((mid_tick, end_tick), (150, 300));

    let variants = [
        ("default.json", ""),
        ("false.json", r#","compact":false"#),
        ("null.json", r#","compact":null"#),
        ("compact.json", r#","compact":true"#),
    ];
    for (file, extra) in variants {
        let cmd = format!(r#"{{"command":"save","session":"{session}","path":"{file}"{extra}}}"#);
        let Response::Saved { path, ticks } = exec(&mut e, &cmd) else {
            panic!("expected Saved for {file}");
        };
        assert_eq!(path, dir.0.join(file));
        assert_eq!(ticks, 300);
    }

    let default_text = std::fs::read_to_string(dir.0.join("default.json")).unwrap();
    let false_text = std::fs::read_to_string(dir.0.join("false.json")).unwrap();
    let null_text = std::fs::read_to_string(dir.0.join("null.json")).unwrap();
    let compact_text = std::fs::read_to_string(dir.0.join("compact.json")).unwrap();

    assert_eq!(
        false_text, default_text,
        "compact: false must match default"
    );
    assert_eq!(null_text, default_text, "compact: null must match default");
    assert!(
        default_text.contains('\n'),
        "default save should remain pretty-printed"
    );
    assert!(
        !compact_text.contains('\n') && !compact_text.contains('\r'),
        "compact save must be single-line JSON without newlines"
    );
    assert!(
        compact_text.len() < default_text.len(),
        "compact save ({} bytes) should be smaller than pretty save ({} bytes)",
        compact_text.len(),
        default_text.len()
    );

    let default_val: Value = serde_json::from_str(&default_text).unwrap();
    let compact_val: Value = serde_json::from_str(&compact_text).unwrap();
    assert_eq!(compact_val, default_val);

    let default_replay: GameReplay = serde_json::from_str(&default_text).unwrap();
    let compact_replay: GameReplay = serde_json::from_str(&compact_text).unwrap();
    assert_eq!(compact_replay, default_replay);

    let Response::Verified { ok, tick, what } =
        exec(&mut e, r#"{"command":"verify","path":"compact.json"}"#)
    else {
        panic!("expected Verified");
    };
    assert_eq!((ok, tick, what), (true, None, None));

    let Response::Opened { tick, hash, .. } = exec(
        &mut e,
        r#"{"command":"load","path":"compact.json","tick":150}"#,
    ) else {
        panic!("expected Opened");
    };
    assert_eq!((tick, hash), (mid_tick, mid_hash));

    let Response::Opened { tick, hash, .. } =
        exec(&mut e, r#"{"command":"load","path":"compact.json"}"#)
    else {
        panic!("expected Opened");
    };
    assert_eq!((tick, hash), (end_tick, end_hash));
}

#[test]
fn compact_save_overwrites_replays_atomically_and_enforces_path_rules() {
    let dir = scratch("overwrite");
    let mut e = engine_with_root(&dir.0);

    let Response::Opened { session, .. } =
        exec(&mut e, r#"{"command":"open","game":"pong","seed":7}"#)
    else {
        panic!("expected Opened");
    };
    exec(
        &mut e,
        &format!(r#"{{"command":"step","session":"{session}","ticks":40}}"#),
    );

    // Pretty save, then overwrite with compact, then overwrite back with pretty.
    exec(
        &mut e,
        &format!(r#"{{"command":"save","session":"{session}","path":"replay.json"}}"#),
    );
    let replay_path = dir.0.join("replay.json");
    assert!(
        std::fs::read_to_string(&replay_path)
            .unwrap()
            .contains('\n')
    );

    exec(
        &mut e,
        &format!(
            r#"{{"command":"save","session":"{session}","path":"replay.json","compact":true}}"#
        ),
    );
    let compact_text = std::fs::read_to_string(&replay_path).unwrap();
    assert!(!compact_text.contains('\n') && !compact_text.contains('\r'));
    let Response::Verified { ok, .. } =
        exec(&mut e, r#"{"command":"verify","path":"replay.json"}"#)
    else {
        panic!("expected Verified");
    };
    assert!(ok);

    exec(
        &mut e,
        &format!(
            r#"{{"command":"save","session":"{session}","path":"replay.json","compact":false}}"#
        ),
    );
    let pretty_text = std::fs::read_to_string(&replay_path).unwrap();
    assert!(pretty_text.contains('\n'));
    let Response::Verified { ok, .. } =
        exec(&mut e, r#"{"command":"verify","path":"replay.json"}"#)
    else {
        panic!("expected Verified");
    };
    assert!(ok);

    // No leftover temp files from atomic writes.
    let leftovers: Vec<_> = std::fs::read_dir(&dir.0)
        .unwrap()
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().to_string_lossy().into_owned();
            name.ends_with(".tmp").then_some(name)
        })
        .collect();
    assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");

    // Refuses to overwrite a non-replay JSON file even when compact is true.
    let foreign = dir.0.join("foreign.json");
    std::fs::write(&foreign, r#"{"hello":"world"}"#).unwrap();
    let cmd = parse_command(&format!(
        r#"{{"command":"save","session":"{session}","path":"foreign.json","compact":true}}"#
    ))
    .unwrap();
    let err = e.execute(cmd, &NoProgress).unwrap_err();
    assert_eq!(err.code, ErrorCode::Path, "{err}");
    assert_eq!(
        std::fs::read_to_string(&foreign).unwrap(),
        r#"{"hello":"world"}"#
    );

    // Still enforces .json extension and root boundary with compact: true.
    for bad_path in ["replay.txt", "../escape.json"] {
        let cmd = parse_command(&format!(
            r#"{{"command":"save","session":"{session}","path":"{bad_path}","compact":true}}"#
        ))
        .unwrap();
        let err = e.execute(cmd, &NoProgress).unwrap_err();
        assert_eq!(err.code, ErrorCode::Path, "{bad_path}: {err}");
    }

    // Unknown session with compact: true fails with UnknownSession and creates no file.
    let missing_session_file = dir.0.join("unknown-session.json");
    let cmd = parse_command(
        r#"{"command":"save","session":"s999","path":"unknown-session.json","compact":true}"#,
    )
    .unwrap();
    let err = e.execute(cmd, &NoProgress).unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownSession, "{err}");
    assert!(
        !missing_session_file.exists(),
        "unknown session save must not create a file"
    );
}

#[test]
fn invalid_compact_values_are_rejected_and_false_or_null_stays_plain_save() {
    let default_cmd =
        parse_command(r#"{"command":"save","session":"s1","path":"a.json"}"#).unwrap();
    assert!(matches!(default_cmd, Command::Save { .. }));

    let false_cmd =
        parse_command(r#"{"command":"save","session":"s1","path":"a.json","compact":false}"#)
            .unwrap();
    assert!(matches!(false_cmd, Command::Save { .. }));

    let null_cmd =
        parse_command(r#"{"command":"save","session":"s1","path":"a.json","compact":null}"#)
            .unwrap();
    assert!(matches!(null_cmd, Command::Save { .. }));

    let compact_cmd =
        parse_command(r#"{"command":"save","session":"s1","path":"a.json","compact":true}"#)
            .unwrap();
    assert!(
        matches!(compact_cmd, Command::SaveCompact { .. }),
        "compact: true should parse as Command::SaveCompact"
    );

    for bad in ["\"true\"", "\"false\"", "1", "0", "-1", "1.5", "[]", "{}"] {
        let json =
            format!(r#"{{"command":"save","session":"s1","path":"a.json","compact":{bad}}}"#);
        let err = parse_command(&json).unwrap_err();
        assert_eq!(err.code, ErrorCode::BadInputs, "{bad}: {err}");
        assert!(
            err.message.contains("compact"),
            "error should name compact for {bad}: {err}"
        );
    }

    for malformed in [
        r#"{"command":"save","path":"a.json","compact":true}"#,
        r#"{"command":"save","session":"s1","compact":true}"#,
        r#"{"command":"save","session":123,"path":"a.json","compact":true}"#,
        r#"{"command":"save","session":"s1","path":123,"compact":true}"#,
    ] {
        let err = parse_command(malformed).unwrap_err();
        assert_eq!(err.code, ErrorCode::BadInputs, "{malformed}: {err}");
    }

    let internal_err =
        parse_command(r#"{"command":"save_compact","session":"s1","path":"a.json"}"#).unwrap_err();
    assert_eq!(internal_err.code, ErrorCode::BadInputs, "{internal_err}");
    assert!(
        internal_err.message.contains("unknown command"),
        "save_compact must not be accepted as a command name: {internal_err}"
    );
}
