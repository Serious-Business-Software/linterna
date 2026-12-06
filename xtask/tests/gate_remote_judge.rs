mod support;

use clap::{Args, FromArgMatches};
use std::os::unix::fs::PermissionsExt;
use support::TempRepo;
use xtask::gate::GateArgs;
use xtask::gate::remote::ship_with;
use xtask::{Report, Status};

fn parse(argv: &[&str]) -> GateArgs {
    let matches = GateArgs::augment_args(clap::Command::new("gate")).get_matches_from(argv);
    GateArgs::from_arg_matches(&matches).unwrap()
}

#[test]
fn the_trusted_judge_is_shipped_and_recorded() {
    let repo = TempRepo::new();
    let (report, bin, parent) = ship_fake(&repo, true);
    let sent = std::fs::read(bin.join("stdin.bin")).unwrap();
    let line = sent.split(|&b| b == b'\n').next().unwrap();
    let header: serde_json::Value = serde_json::from_slice(line).unwrap();
    assert_eq!(header["gate"], parent.as_str());
    let app = std::fs::read_to_string(bin.join("app.txt")).unwrap();
    assert_eq!(app, "# the parent's app\n");
    let env = &report.rows.iter().find(|r| r.0 == "env").unwrap().2;
    assert!(env.contains(&format!("judge {parent}")), "{env}");
    assert!(report.failed(), "a failed modal run must fail the gate");
}

#[test]
fn a_parent_without_a_modal_app_fails_closed() {
    let repo = TempRepo::new();
    let (report, bin, _) = ship_fake(&repo, false);
    assert!(!bin.join("stdin.bin").exists(), "nothing may be shipped");
    let size = &report.rows.iter().find(|r| r.0 == "size").unwrap();
    assert_eq!(size.1, Status::Fail);
    assert!(size.2.contains("has no Modal app"), "{}", size.2);
}

/// Ships with a fake `modal` that saves its stdin and the app file it was given, then fails.
fn ship_fake(repo: &TempRepo, with_app: bool) -> (Report, std::path::PathBuf, String) {
    let parent = match with_app {
        true => repo.commit(&[("xtask/modal/gate.py", "# the parent's app\n")]),
        false => repo.commit(&[("a.txt", "a\n")]),
    };
    let candidate = repo.commit(&[("xtask/modal/gate.py", "# a candidate's own app\n")]);
    let bin = repo.path.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let modal = bin.join("modal");
    let script = "#!/bin/sh\nhere=$(dirname \"$0\")\nfor a in \"$@\"; do case \"$a\" in *::main) cat \"${a%::main}\" > \"$here/app.txt\";; esac; done\ncat > \"$here/stdin.bin\"\nexit 1\n";
    std::fs::write(&modal, script).unwrap();
    std::fs::set_permissions(&modal, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut path = bin.as_os_str().to_owned();
    path.push(":/bin:/usr/bin");
    let mut report = Report::default();
    report.start_clock();
    report.add("env", Status::Pass, "local");
    report.add("parent", Status::Pass, "first parent");
    report.add("clean", Status::Pass, "clean");
    let checks = vec![("clean".to_string(), true), ("size".to_string(), true)];
    let held = repo.path.join("no-held-out");
    let args = parse(&["gate", "--remote"]);
    ship_with(
        &mut report,
        &repo.path,
        &args,
        &parent,
        &candidate,
        &checks,
        &held,
        Ok((parent.clone(), parent.clone())),
        Some(path),
    );
    (report, bin, parent)
}
