use xtask::gate::remote::{parse_result, sanitize};

const SECRET: &str = "\"name\": \"hidden-9m\", \"capacity\": 9123457";

#[test]
fn an_error_keeps_its_label_and_exit_code_only() {
    assert_eq!(
        sanitize("xp build failed (exit 101)"),
        "xp build failed (exit 101)"
    );
    let leaked = format!("xp runner failed (exit 3): thread panicked: {SECRET}\nmore {SECRET}");
    assert_eq!(sanitize(&leaked), "xp runner failed (exit 3)");
    let long = "x".repeat(1000);
    assert!(sanitize(&long).len() <= 160);
    assert!(!sanitize("bad {\"capacity\" 9123457}").contains('{'));
}

#[test]
fn held_out_text_in_a_remote_error_never_reaches_the_report() {
    let error = serde_json::json!({ "error": format!("cargo failed: {SECRET}") }).to_string();
    let e = parse_result(&error).unwrap_err();
    assert!(!e.contains("hidden-9m") && !e.contains("9123457"), "{e}");
    let xp = serde_json::json!({
        "rows": [["size", "PASS", "1 line"]],
        "timings": [],
        "xp": { "error": format!("xp runner failed (exit 101): {SECRET}") },
        "info": "container",
    });
    let run = parse_result(&xp.to_string()).unwrap();
    let e = run.xp.unwrap_err();
    assert_eq!(e, "xp runner failed (exit 101)");
}

#[test]
fn children_never_see_the_held_out_identity() {
    let mut cmd = std::process::Command::new("true");
    let vars = ["ENGINE_GATE_HELD_UID", "ENGINE_GATE_HELD_GID"];
    xtask::gate::env::scrub_from(&mut cmd, vars.iter().map(std::ffi::OsString::from));
    let removed = cmd.get_envs().filter(|(_, v)| v.is_none()).count();
    assert_eq!(removed, 2);
}
