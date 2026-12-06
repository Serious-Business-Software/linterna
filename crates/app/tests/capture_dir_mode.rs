use serde_json::Value;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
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
    let dir = std::env::temp_dir().join(format!("linterna-capdir-{}-{name}", std::process::id()));
    std::fs::create_dir_all(dir.join("root")).unwrap();
    ScratchDir(dir.canonicalize().unwrap())
}

/// Opens bots-only Pong in `linterna repl --root <root>`, captures with no directory given and returns the
/// capture's answer.
fn capture_in(root: &Path) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_linterna"))
        .args(["repl", "--root"])
        .arg(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, r#"{{"command": "open", "game": "pong", "seed": 1}}"#).unwrap();
    writeln!(
        stdin,
        r#"{{"command": "capture", "session": "s1", "size": [64, 36]}}"#
    )
    .unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "{text}");
    lines[1].clone()
}

#[test]
fn the_default_capture_directory_is_owner_only_inside_the_root() {
    let tmp = scratch("mode");
    let root = tmp.0.join("root");
    let answer = capture_in(&root);
    assert_eq!(answer["ok"], true, "{answer}");
    let dir = root.join(".linterna/captures");
    assert_eq!(
        answer["path"],
        dir.join("s1-t0.png").display().to_string(),
        "{answer}"
    );
    let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "{mode:o}");
}

#[test]
fn a_capture_directory_linked_out_of_the_root_is_refused() {
    let tmp = scratch("link");
    let root = tmp.0.join("root");
    let elsewhere = tmp.0.join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, root.join(".linterna")).unwrap();
    let answer = capture_in(&root);
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(answer["error"]["code"], "path", "{answer}");
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}
