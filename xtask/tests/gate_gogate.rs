mod support;

use clap::{Args, FromArgMatches};
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use support::TempRepo;
use xtask::gate::GateArgs;
use xtask::gate::gogate::{parse_log, ship_with};
use xtask::gate::remote::{Backend, parse_backend, resolve_backend};
use xtask::{Report, Status};

fn parse(argv: &[&str]) -> GateArgs {
    let matches = GateArgs::augment_args(clap::Command::new("gate")).get_matches_from(argv);
    GateArgs::from_arg_matches(&matches).unwrap()
}

fn shipped_config() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("gate.toml");
    std::fs::read_to_string(path).expect("xtask/gate.toml exists")
}

fn seed_report() -> Report {
    let mut report = Report::default();
    report.start_clock();
    report.add("env", Status::Pass, "local");
    report.add("parent", Status::Pass, "first parent");
    report.add("clean", Status::Pass, "clean");
    report
}

fn fake_gogate(dir: &Path, body: &str) -> OsString {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = format!("#!/bin/sh\nhere=$(dirname \"$0\")\n{body}\n");
    let path = bin.join("gogate");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut env_path = bin.as_os_str().to_owned();
    env_path.push(":/bin:/usr/bin");
    env_path
}

#[test]
fn shipped_config_selects_gogate_and_never_modal() {
    let text = shipped_config();
    assert_eq!(parse_backend(&text), Ok(Backend::Gogate), "{text}");
    assert_eq!(
        resolve_backend(false, false, Some(&text)),
        Ok(Backend::Gogate)
    );
    assert_eq!(
        resolve_backend(true, false, Some(&text)),
        Ok(Backend::Gogate)
    );
    assert_eq!(
        resolve_backend(false, true, Some(&text)),
        Ok(Backend::Local)
    );
    assert_eq!(
        resolve_backend(true, false, Some("ENGINE_GATE_REMOTE = \"local\"\n")),
        Ok(Backend::Gogate)
    );
}

#[test]
fn modal_config_is_refused_unless_local_is_forced() {
    let modal = "ENGINE_GATE_REMOTE = \"modal\"\n";
    assert_eq!(parse_backend(modal), Ok(Backend::Modal));
    let err = resolve_backend(false, false, Some(modal)).unwrap_err();
    assert!(err.contains("Modal is disabled"), "{err}");
    let err = resolve_backend(true, false, Some(modal)).unwrap_err();
    assert!(err.contains("Modal is disabled"), "{err}");
    assert_eq!(
        resolve_backend(false, true, Some(modal)),
        Ok(Backend::Local)
    );
    assert!(resolve_backend(true, true, None).is_err());
}

#[test]
fn gogate_pushes_refs_submits_and_merges_passed_report() {
    let repo = TempRepo::new();
    let mirror = TempRepo::new();
    let bare = mirror.path.join("mirror.git");
    mirror.git(&["init", "-q", "--bare", bare.to_str().unwrap()]);
    repo.git(&["remote", "add", "hz", bare.to_str().unwrap()]);
    let parent = repo.commit(&[("a.txt", "a\n")]);
    let candidate = repo.commit(&[("a.txt", "b\n")]);
    let body = r#"
if [ "$1" = "submit" ]; then
  printf '%s\n' "$@" > "$here/submit-args.txt"
  echo "gate: g-42 queued" >&2
  echo "g-42 c passed 12s GATE: PASS (step tier)"
  exit 0
fi
if [ "$1" = "logs" ]; then
  cat <<'EOF'
[gogate 05:00:00] g-42 c on hel1 slot 1 (attempt 1)
[PASS] env: remote env; mode: local (forced by --local)
[PASS] parent: parent ok
[PASS] clean: candidate is a commit and the tree is clean
[PASS] size: 10 changed engine source lines (limit 300), 10 with game lines (limit 600)
[SKIP] twins: SKIP (inactive)
[time] 0.2 s env
[time] 0.1 s size
[time] 12.0 s total
GATE: PASS (step tier)
EOF
  exit 0
fi
exit 2
"#;
    let path = fake_gogate(&mirror.path, body);
    let mut report = seed_report();
    let checks = vec![
        ("clean".to_string(), true),
        ("size".to_string(), true),
        ("twins".to_string(), false),
    ];
    let args = parse(&[
        "gate",
        "--full",
        "--allow-protected-edits",
        "xtask/gate.toml",
    ]);
    ship_with(
        &mut report,
        &repo.path,
        &args,
        (&parent, &candidate),
        &checks,
        Ok((parent.clone(), parent.clone())),
        Some(path),
    );
    assert!(!report.failed(), "rows: {:?}", report.rows);
    let refs = mirror.git(&[
        "--git-dir",
        bare.to_str().unwrap(),
        "for-each-ref",
        "--format=%(refname) %(objectname)",
    ]);
    assert!(
        refs.contains(&format!("refs/heads/gate/judge-{} {parent}", &parent[..12])),
        "{refs}"
    );
    assert!(
        refs.contains(&format!("refs/heads/gate/{} {parent}", &parent[..12])),
        "{refs}"
    );
    assert!(
        refs.contains(&format!("refs/heads/gate/{} {candidate}", &candidate[..12])),
        "{refs}"
    );
    let sent = std::fs::read_to_string(mirror.path.join("bin/submit-args.txt")).unwrap();
    assert!(sent.contains("--judge\n"), "{sent}");
    assert!(sent.contains("--wait\n"), "{sent}");
    assert!(
        sent.contains("--\n--full\n--allow-protected-edits\nxtask/gate.toml\n"),
        "{sent}"
    );
    let env_row = &report.rows.iter().find(|r| r.0 == "env").unwrap().2;
    assert!(env_row.contains(&format!("judge {parent}")), "{env_row}");
    assert!(env_row.contains("gogate g-42"), "{env_row}");
}

#[test]
fn gogate_fails_closed_on_missing_cli_bad_remote_or_disagreeing_verdict() {
    let repo = TempRepo::new();
    let mirror = TempRepo::new();
    let bare = mirror.path.join("mirror.git");
    mirror.git(&["init", "-q", "--bare", bare.to_str().unwrap()]);
    repo.git(&["remote", "add", "hz", bare.to_str().unwrap()]);
    let parent = repo.commit(&[("a.txt", "a\n")]);
    let candidate = repo.commit(&[("a.txt", "b\n")]);
    let checks = vec![("clean".to_string(), true), ("size".to_string(), true)];
    let args = parse(&["gate"]);

    // Missing CLI fails closed.
    let empty_bin = mirror.path.join("empty-bin");
    std::fs::create_dir_all(&empty_bin).unwrap();
    let mut report = seed_report();
    ship_with(
        &mut report,
        &repo.path,
        &args,
        (&parent, &candidate),
        &checks,
        Ok((parent.clone(), parent.clone())),
        Some(empty_bin.as_os_str().to_owned()),
    );
    assert!(report.failed());
    let size = report.rows.iter().find(|r| r.0 == "size").unwrap();
    assert_eq!(size.1, Status::Fail);
    assert!(size.2.contains("gogate"), "{}", size.2);

    // Invalid remote name is refused before pushing.
    repo.git(&["config", "gogate.remote", "-bad"]);
    let path = fake_gogate(&mirror.path, "exit 0");
    let mut report = seed_report();
    ship_with(
        &mut report,
        &repo.path,
        &args,
        (&parent, &candidate),
        &checks,
        Ok((parent.clone(), parent.clone())),
        Some(path),
    );
    assert!(report.failed());
    let size = report.rows.iter().find(|r| r.0 == "size").unwrap();
    assert!(size.2.contains("invalid gogate remote"), "{}", size.2);
    repo.git(&["config", "--unset", "gogate.remote"]);

    // Exit 0 with a FAIL row in logs fails closed (verdict disagreement).
    let lying = r#"
if [ "$1" = "submit" ]; then
  echo "g-99 c passed 3s GATE: PASS (step tier)"
  exit 0
fi
if [ "$1" = "logs" ]; then
  echo "[FAIL] size: 999 lines"
  echo "GATE: PASS (step tier)"
  exit 0
fi
exit 2
"#;
    let path = fake_gogate(&mirror.path, lying);
    let mut report = seed_report();
    ship_with(
        &mut report,
        &repo.path,
        &args,
        (&parent, &candidate),
        &checks,
        Ok((parent.clone(), parent.clone())),
        Some(path),
    );
    assert!(report.failed());
}

#[test]
fn parse_log_handles_multiline_failures_and_deduplicates_parallel_stage() {
    let log = "\
[PASS] answer_key: 10 passed
[PASS] static: fmt ok
[FAIL] tests: cargo test failed:
line 1 of failure
line 2 of failure
[PASS] answer_key: 10 passed (merged)
[time] 1.5 s cargo build (in gate-abc)
[time] 0.2 s static
[time] 5.0 s tests
[time] 6.7 s total
GATE: FAIL
";
    let parsed = parse_log(log);
    assert_eq!(parsed.rows.len(), 3);
    assert_eq!(parsed.rows[0].0, "static");
    assert_eq!(parsed.rows[1].0, "tests");
    assert_eq!(parsed.rows[1].1, Status::Fail);
    assert!(parsed.rows[1].2.contains("line 2 of failure"));
    assert_eq!(parsed.rows[2].0, "answer_key");
    assert_eq!(parsed.rows[2].2, "10 passed (merged)");
    assert_eq!(parsed.timings.len(), 2);
    assert_eq!(parsed.timings[0].0, "static");
    assert_eq!(parsed.timings[1].0, "tests");
}
