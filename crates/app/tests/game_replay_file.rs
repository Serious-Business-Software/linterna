use app::registry;

fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{}-{name}", std::process::id()))
}

#[test]
fn corrupted_or_missing_replay_files_are_errors_not_panics() {
    let path = temp("corrupt.json");
    for text in [
        "",
        "not json",
        "{\"version\": 1}",
        "[1, 2, 3]",
        "{\"game\": \"pong\"}",
    ] {
        std::fs::write(&path, text).unwrap();
        assert!(registry::verify_command(&path).is_err(), "{text:?}");
    }
    let _ = std::fs::remove_file(&path);
    assert!(registry::verify_command(&path).is_err(), "a missing file");
}
