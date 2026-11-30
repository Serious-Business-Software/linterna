mod support;

use std::time::Duration;
use support::TempRepo;
use xtask::{Report, Status, Tier};

/// The `| <check> | <seconds> |` rows of the report's timing table.
fn timing_rows(text: &str) -> Vec<(String, f64)> {
    let table = text
        .split("## Timing")
        .nth(1)
        .expect("the report has a timing section");
    table
        .lines()
        .filter_map(|l| {
            let cells: Vec<&str> = l.split('|').map(str::trim).collect();
            match cells.as_slice() {
                ["", check, secs, ""] => Some((check.to_string(), secs.parse::<f64>().ok()?)),
                _ => None,
            }
        })
        .collect()
}

#[test]
fn the_report_has_a_timing_table_with_each_rows_wall_time() {
    let repo = TempRepo::new();
    let mut report = Report::default();
    report.start_clock();
    std::thread::sleep(Duration::from_millis(300));
    report.add("slow", Status::Pass, "took a while");
    report.add("quick", Status::Skip, "SKIP (inactive)");
    report.note_time("lock wait", 2.5);
    let path = repo.path.join("target/gate/report.md");
    report.write(&path, Tier::Step).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("| check | seconds |"), "{text}");
    let rows = timing_rows(&text);
    let secs = |name: &str| rows.iter().find(|r| r.0 == name).map(|r| r.1);
    let slow = secs("slow").expect("slow row");
    assert!((0.3..5.0).contains(&slow), "{text}");
    assert!(secs("quick").expect("quick row") < 0.3, "{text}");
    assert_eq!(secs("lock wait"), Some(2.5), "{text}");
    let total = secs("total").expect("total row");
    assert!(total >= slow, "{text}");
    assert_eq!(
        text.lines().last(),
        Some("GATE: PASS (step tier)"),
        "{text}"
    );
}

#[test]
fn the_check_table_is_unchanged_and_comes_first() {
    let repo = TempRepo::new();
    let mut report = Report::default();
    report.start_clock();
    report.add("size", Status::Fail, "too big");
    let path = repo.path.join("r.md");
    report.write(&path, Tier::Step).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let table = text.find("| size | FAIL | too big |").expect("check row");
    assert!(table < text.find("## Timing").unwrap(), "{text}");
    assert_eq!(text.lines().last(), Some("GATE: FAIL"), "{text}");
    assert_eq!(report.rows.len(), 1);
}

#[test]
fn a_report_without_a_started_clock_still_times_from_its_first_row() {
    let mut report = Report::default();
    report.add("a", Status::Pass, "x");
    std::thread::sleep(Duration::from_millis(100));
    report.add("b", Status::Pass, "y");
    let a = report.timings.iter().find(|t| t.0 == "a").unwrap().1;
    let b = report.timings.iter().find(|t| t.0 == "b").unwrap().1;
    assert!(a < 0.1, "{a}");
    assert!(b >= 0.1, "{b}");
}
