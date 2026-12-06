mod support;

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};
use support::TempRepo;
use xtask::gate::remote::{ModalCall, invoke};

const GOOD: &str = r#"{"rows": [["size", "PASS", "1 line"]], "timings": [], "xp": {"hashes": ["00000000000000a1"]}, "info": "fake"}"#;

/// A fake `modal` in `dir` running `body` after it has saved its stdin, arguments and one variable next to itself
/// and found the `-w` result path as `$out`.
fn fake_modal(dir: &Path, body: &str) {
    let script = format!(
        "#!/bin/sh\nhere=$(dirname \"$0\")\necho \"$@\" > \"$here/args.txt\"\necho \"$LINTERNA_TEST_VAR\" > \"$here/env.txt\"\nout=\nwhile [ $# -gt 0 ]; do if [ \"$1\" = -w ]; then out=\"$2\"; fi; shift; done\ncat > \"$here/stdin.bin\"\n{body}\n"
    );
    let path = dir.join("modal");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn search_path(dir: &Path) -> OsString {
    let mut p = dir.as_os_str().to_owned();
    p.push(":/bin:/usr/bin");
    p
}

fn call(dir: &Path, timeout: Duration) -> ModalCall {
    ModalCall {
        app: dir.join("gate.py"),
        stdin: b"header\nbundle bytes".to_vec(),
        env: vec![("LINTERNA_TEST_VAR".into(), "seen".into())],
        timeout,
        path: Some(search_path(dir)),
    }
}

fn run(body: &str) -> Result<xtask::gate::remote::RemoteRun, String> {
    let repo = TempRepo::new();
    fake_modal(&repo.path, body);
    invoke(&call(&repo.path, Duration::from_secs(30)))
}

#[test]
fn a_good_result_is_read_from_the_result_file() {
    let repo = TempRepo::new();
    fake_modal(&repo.path, &format!("printf '%s' '{GOOD}' > \"$out\""));
    let run = invoke(&call(&repo.path, Duration::from_secs(30))).unwrap();
    assert_eq!(run.rows[0].0, "size");
    let sent = std::fs::read(repo.path.join("stdin.bin")).unwrap();
    assert_eq!(sent, b"header\nbundle bytes");
    let args = std::fs::read_to_string(repo.path.join("args.txt")).unwrap();
    assert!(args.starts_with("run "), "{args}");
    assert!(args.contains("gate.py"), "{args}");
    let env = std::fs::read_to_string(repo.path.join("env.txt")).unwrap();
    assert_eq!(env.trim(), "seen");
}

#[test]
fn a_missing_cli_fails_closed() {
    let repo = TempRepo::new();
    let e = invoke(&call(&repo.path, Duration::from_secs(30))).unwrap_err();
    assert!(e.contains("modal CLI is not installed"), "{e}");
}

#[test]
fn missing_auth_fails_closed() {
    let e = run("echo 'Token missing. Could not authenticate client.' >&2\nexit 1").unwrap_err();
    assert!(e.contains("not authenticated"), "{e}");
}

#[test]
fn an_image_build_failure_fails_closed() {
    let e = run("echo 'Image build for im-abc123 failed. See the build logs.' >&2\nexit 1")
        .unwrap_err();
    assert!(e.contains("image build failed"), "{e}");
}

#[test]
fn any_other_modal_error_fails_closed_with_its_last_line() {
    let e = run("echo 'starting' >&2\necho 'grpc: connection reset' >&2\nexit 3").unwrap_err();
    assert!(e.contains("exited with status 3"), "{e}");
    assert!(e.contains("grpc: connection reset"), "{e}");
}

#[test]
fn a_timeout_fails_closed_and_stops_modal() {
    let repo = TempRepo::new();
    fake_modal(&repo.path, "exec sleep 20");
    let started = Instant::now();
    let e = invoke(&call(&repo.path, Duration::from_millis(500))).unwrap_err();
    assert!(e.contains("timed out after"), "{e}");
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn malformed_or_missing_output_fails_closed() {
    let e = run("printf 'garbage' > \"$out\"").unwrap_err();
    assert!(e.contains("malformed remote result"), "{e}");
    let e = run("exit 0").unwrap_err();
    assert!(e.contains("malformed remote result"), "{e}");
    let e =
        run("printf '%s' '{\"error\": \"held-out scenarios missing\"}' > \"$out\"").unwrap_err();
    assert!(e.contains("held-out scenarios missing"), "{e}");
}
