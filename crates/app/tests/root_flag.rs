use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> ScratchDir {
    let dir = std::env::temp_dir().join(format!("linterna-root-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

/// Feeds `lines` to `linterna repl --root <root>` and returns each JSON line it printed.
fn repl(root: &Path, lines: &[String]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .arg("repl")
        .arg("--root")
        .arg(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for line in lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn repl_keeps_files_inside_its_root() {
    let root = scratch("repl");
    let outside = scratch("repl-outside");
    let escape = serde_json::to_string(&outside.0.join("x.json")).unwrap();
    let out = repl(
        &root.0,
        &[
            r#"{"command": "open", "game": "pong", "seed": 1}"#.to_string(),
            r#"{"command": "save", "session": "s1", "path": "kept.json"}"#.to_string(),
            format!(r#"{{"command": "save", "session": "s1", "path": {escape}}}"#),
            r#"{"command": "save", "session": "s1", "path": "../up.json"}"#.to_string(),
        ],
    );
    assert_eq!(out.len(), 4, "{out:?}");
    assert_eq!(out[1]["ok"], true, "{}", out[1]);
    assert!(root.0.join("kept.json").exists());
    for refused in &out[2..] {
        assert_eq!(refused["ok"], false, "{refused}");
        assert_eq!(refused["error"]["code"], "path", "{refused}");
    }
    assert_eq!(std::fs::read_dir(&outside.0).unwrap().count(), 0);
}

#[test]
fn a_missing_root_is_an_error() {
    for front in ["mcp", "repl"] {
        let out = Command::new(env!("CARGO_BIN_EXE_linterna"))
            .args([front, "--root", "/no/such/linterna/root"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty(), "nothing on stdout");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("the file root /no/such/linterna/root"),
            "{stderr}"
        );
    }
}
