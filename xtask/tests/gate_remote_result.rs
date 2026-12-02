mod support;

use support::TempRepo;
use xtask::gate::remote::{cross_platform, merge, parse_result};
use xtask::{Report, Status, Tier};

const H1: &str = "00000000000000a1";
const H2: &str = "00000000000000b2";
const H3: &str = "00000000000000c3";

/// The registry as the gate reads it: (id, active).
fn registry() -> Vec<(String, bool)> {
    let ids = [
        ("clean", true),
        ("size", true),
        ("protected", true),
        ("tests", true),
        ("twins", false),
        ("determinism", true),
    ];
    ids.iter().map(|(i, a)| (i.to_string(), *a)).collect()
}

fn remote_json(determinism: &str, xp: &str) -> String {
    format!(
        r#"{{"rows": [
            ["env", "PASS", "no override files above the worktrees"],
            ["parent", "PASS", "parent abc: first parent"],
            ["clean", "PASS", "candidate is a commit and the tree is clean"],
            ["size", "PASS", "12 lines"],
            ["protected", "PASS", "none"],
            ["tests", "PASS", "10 passed (debug), 10 passed (release)"],
            ["answer_key", "PASS", "10 passed against the parent's tests"],
            ["twins", "SKIP", "SKIP (inactive)"],
            ["determinism", "{determinism}", "step tier: swarm-100k 3s"]
        ],
        "timings": [["lock wait (not in total)", 0.0], ["size", 1.5], ["tests", 100.25]],
        "xp": {xp},
        "info": "Modal, 32 CPUs, rustc 1.95.0"}}"#
    )
}

/// The local identity rows, as the remote gate writes them before shipping.
fn local_report() -> Report {
    let mut r = Report::default();
    r.start_clock();
    r.add("env", Status::Pass, "local env; mode: remote (Modal)");
    r.add("parent", Status::Pass, "parent abc: first parent");
    r.add(
        "clean",
        Status::Pass,
        "candidate is a commit and the tree is clean",
    );
    r
}

fn hashes(h: &[&str]) -> Vec<String> {
    h.iter().map(|s| s.to_string()).collect()
}

fn names(r: &Report) -> Vec<&str> {
    r.rows.iter().map(|r| r.0.as_str()).collect()
}

fn row<'a>(r: &'a Report, name: &str) -> &'a (String, Status, String) {
    r.rows.iter().find(|x| x.0 == name).expect(name)
}

#[test]
fn a_remote_result_parses_into_rows_timings_and_hashes() {
    let run = parse_result(&remote_json(
        "PASS",
        &format!(r#"{{"hashes": ["{H1}", "{H2}"]}}"#),
    ))
    .unwrap();
    assert_eq!(run.rows.len(), 9);
    assert_eq!(run.rows[6].0, "answer_key");
    assert_eq!(run.rows[7].1, Status::Skip);
    assert_eq!(run.timings[2], ("tests".to_string(), 100.25));
    assert_eq!(run.xp, Ok(hashes(&[H1, H2])));
    assert!(run.info.contains("32 CPUs"));
}

#[test]
fn a_remote_error_or_hash_error_is_kept() {
    let run = parse_result(r#"{"error": "image build failed"}"#);
    assert!(matches!(run, Err(e) if e.contains("image build failed")));
    let run = parse_result(&remote_json("PASS", r#"{"error": "no swarm-100k"}"#)).unwrap();
    assert_eq!(run.xp, Err("no swarm-100k".to_string()));
}

#[test]
fn malformed_results_are_errors() {
    for text in [
        "",
        "not json",
        "{}",
        r#"{"rows": [], "timings": [], "xp": {"hashes": []}, "info": ""}"#,
        &remote_json("MAYBE", r#"{"hashes": []}"#),
        &remote_json("PASS", r#"{"hashes": ["xyz"]}"#),
        &remote_json("PASS", "7"),
        &remote_json("PASS", r#"{"hashes": []}"#).replace(r#""info": "#, r#""inf": "#),
    ] {
        assert!(parse_result(text).is_err(), "accepted {text:?}");
    }
}

#[test]
fn identical_hashes_pass_and_a_difference_names_its_tick() {
    assert_eq!(
        cross_platform(&hashes(&[H1, H2]), &hashes(&[H1, H2])),
        Ok(())
    );
    let e = cross_platform(&hashes(&[H1, H2, H3]), &hashes(&[H1, H3, H3])).unwrap_err();
    assert_eq!(e, "cross-platform divergence at tick 1");
    let e = cross_platform(&hashes(&[H1, H2]), &hashes(&[H1])).unwrap_err();
    assert_eq!(e, "cross-platform divergence at tick 1");
    assert!(cross_platform(&[], &[]).is_err());
}

#[test]
fn a_merged_report_has_the_local_shape() {
    let xp = format!(r#"{{"hashes": ["{H1}", "{H2}"]}}"#);
    let mut report = local_report();
    let run = parse_result(&remote_json("PASS", &xp));
    merge(&mut report, run, Ok(hashes(&[H1, H2])), &registry());
    let want = [
        "env",
        "parent",
        "clean",
        "size",
        "protected",
        "tests",
        "answer_key",
        "twins",
        "determinism",
    ];
    assert_eq!(names(&report), want);
    assert!(!report.failed(), "{:?}", report.rows);
    assert!(row(&report, "env").2.contains("remote: Modal, 32 CPUs"));
    assert!(row(&report, "determinism").2.contains("cross-platform"));
    let repo = TempRepo::new();
    let path = repo.path.join("r.md");
    report.write(&path, Tier::Step).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("# Gate report\n\n| check | status | detail |\n"));
    assert!(text.contains("| tests | 100.2"), "{text}");
    assert_eq!(text.lines().last(), Some("GATE: PASS (step tier)"));
}

#[test]
fn a_cross_platform_mismatch_fails_determinism() {
    let xp = format!(r#"{{"hashes": ["{H1}", "{H2}"]}}"#);
    let mut report = local_report();
    merge(
        &mut report,
        parse_result(&remote_json("PASS", &xp)),
        Ok(hashes(&[H1, H3])),
        &registry(),
    );
    let (_, status, detail) = row(&report, "determinism");
    assert_eq!(*status, Status::Fail);
    assert!(
        detail.starts_with("cross-platform divergence at tick 1"),
        "{detail}"
    );
    let mut report = local_report();
    merge(
        &mut report,
        parse_result(&remote_json("SKIP", &xp)),
        Err("build failed".into()),
        &registry(),
    );
    assert_eq!(row(&report, "determinism").1, Status::Fail);
}

#[test]
fn a_failed_remote_check_or_identity_row_fails_the_merged_report() {
    let xp = format!(r#"{{"hashes": ["{H1}"]}}"#);
    let text = remote_json("PASS", &xp).replace(r#"["parent", "PASS""#, r#"["parent", "FAIL""#);
    let mut report = local_report();
    merge(
        &mut report,
        parse_result(&text),
        Ok(hashes(&[H1])),
        &registry(),
    );
    assert_eq!(row(&report, "parent").1, Status::Fail);
    assert!(row(&report, "parent").2.contains("remote: parent abc"));
}

#[test]
fn a_remote_error_fails_every_active_check_and_keeps_the_shape() {
    let mut report = local_report();
    merge(
        &mut report,
        Err("modal is not authenticated".into()),
        Ok(vec![]),
        &registry(),
    );
    let want = [
        "env",
        "parent",
        "clean",
        "size",
        "protected",
        "tests",
        "twins",
        "determinism",
    ];
    assert_eq!(names(&report), want);
    for name in ["size", "protected", "tests", "determinism"] {
        let (_, status, detail) = row(&report, name);
        assert_eq!(*status, Status::Fail, "{name}");
        assert!(
            detail.contains("modal is not authenticated"),
            "{name}: {detail}"
        );
    }
    assert_eq!(row(&report, "twins").1, Status::Skip);
    assert_eq!(report.verdict(Tier::Step), "GATE: FAIL");
}

#[test]
fn a_result_missing_an_active_check_fails_closed() {
    let xp = format!(r#"{{"hashes": ["{H1}"]}}"#);
    let text = remote_json("PASS", &xp).replace(r#"["size", "PASS", "12 lines"],"#, "");
    let mut report = local_report();
    merge(
        &mut report,
        parse_result(&text),
        Ok(hashes(&[H1])),
        &registry(),
    );
    assert!(report.failed(), "{:?}", report.rows);
    assert_eq!(row(&report, "size").1, Status::Fail);
}
