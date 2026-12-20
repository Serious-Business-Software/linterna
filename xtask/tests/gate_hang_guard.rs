//! GG-1: a new test that blocks on the parent (an open stdin, a tick loop to `u32::MAX`) used to hang red_green until
//! the gogate job timed out. The parent run now has a wall-clock limit; past it the whole process tree is killed and
//! red_green names the tests that never finished.
mod support;
use std::process::Command;
use std::time::{Duration, Instant};
use support::TempRepo;
use xtask::gate::checks::red_green::{RedFlags, check_flags_limited};
use xtask::gate::limit::{hang_detail, run_limited, unfinished};
use xtask::{Report, Status};

fn alive(pid: &str) -> bool {
    let out = Command::new("ps").args(["-o", "stat=", "-p", pid]).output();
    let stat = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    // A zombie is dead; it only waits for its new parent to reap it.
    stat.is_ok_and(|s| !s.is_empty() && !s.starts_with('Z'))
}

#[test]
fn a_run_past_its_limit_is_killed_with_its_whole_process_tree() {
    let dir = std::env::temp_dir().join(format!("xtask-hang-guard-{}-tree", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pid_file = dir.join("grandchild.pid");
    let script = "sleep 60 & echo $! > \"$1\"; echo started; wait";
    let mut cmd = Command::new("sh");
    cmd.args(["-c", script, "sh"]).arg(&pid_file);
    let started = Instant::now();
    let run = run_limited(&mut cmd, Duration::from_millis(1500)).unwrap();
    assert!(run.timed_out, "{}", run.output);
    assert!(!run.ok);
    assert!(run.output.contains("started"), "partial output is kept");
    assert!(started.elapsed() < Duration::from_secs(20));
    let pid = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .to_string();
    let gone = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(50));
        !alive(&pid)
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert!(gone, "the background grandchild {pid} survived the kill");
}

#[test]
fn a_run_inside_its_limit_keeps_its_output_and_status() {
    let mut ok = Command::new("sh");
    ok.args(["-c", "echo out; echo err >&2"]);
    let run = run_limited(&mut ok, Duration::from_secs(30)).unwrap();
    assert!(run.ok && !run.timed_out);
    assert!(run.output.contains("out") && run.output.contains("err"));
    let mut failing = Command::new("sh");
    failing.args(["-c", "exit 3"]);
    let run = run_limited(&mut failing, Duration::from_secs(30)).unwrap();
    assert!(!run.ok && !run.timed_out);
}

#[test]
fn a_run_never_reads_the_gate_stdin() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "cat; echo eof"]);
    let run = run_limited(&mut cmd, Duration::from_secs(30)).unwrap();
    assert!(run.ok && run.output.contains("eof"), "{}", run.output);
}

#[test]
fn the_unfinished_tests_are_the_listed_ones_without_a_result() {
    let list = "t::fast: test\nt::slow: test\nt::waits: test\n\n3 tests, 0 benchmarks\n";
    let partial =
        "running 3 tests\ntest t::fast ... ok\ntest t::slow has been running for over 60 seconds\n";
    assert_eq!(unfinished(list, partial), vec!["t::slow", "t::waits"]);
    let detail = hang_detail("crates/a/tests/t.rs", &unfinished(list, partial), 120);
    assert_eq!(
        detail,
        "crates/a/tests/t.rs: t::slow, t::waits did not finish within 120 s on the parent (a new test must fail \
         fast on the parent, not hang)"
    );
    let unknown = hang_detail("crates/a/tests/t.rs", &[], 5);
    assert!(unknown.starts_with("crates/a/tests/t.rs: a test did not finish within 5 s"));
}

const ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MANIFEST: &str = "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";

#[test]
fn red_green_fails_a_new_test_that_hangs_on_the_parent_instead_of_waiting() {
    let repo = TempRepo::new();
    let parent = repo.commit(&[
        (".gitignore", "target\nCargo.lock\n"),
        ("Cargo.toml", ROOT),
        ("crates/a/Cargo.toml", MANIFEST),
        (
            "crates/a/src/lib.rs",
            "pub fn ready() -> bool { loop { std::thread::sleep(std::time::Duration::from_secs(1)); } }\n",
        ),
    ]);
    let candidate = repo.commit(&[
        ("crates/a/src/lib.rs", "pub fn ready() -> bool { true }\n"),
        (
            "crates/a/tests/wait.rs",
            "#[test]\nfn quick() {}\n#[test]\nfn becomes_ready() { assert!(a::ready()); }\n",
        ),
    ]);
    let started = Instant::now();
    let mut report = Report::default();
    let flags = RedFlags::default();
    check_flags_limited(
        &mut report,
        &repo.path,
        (&parent, &candidate),
        &flags,
        &[],
        None,
        Duration::from_secs(3),
    );
    let (_, status, detail) = &report.rows[0];
    assert_eq!(*status, Status::Fail, "{detail}");
    assert_eq!(
        detail,
        "crates/a/tests/wait.rs: becomes_ready did not finish within 3 s on the parent (a new test must fail fast \
         on the parent, not hang)"
    );
    assert!(started.elapsed() < Duration::from_secs(240));
}
