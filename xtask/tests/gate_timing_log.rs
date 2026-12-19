use std::path::Path;
use std::time::Duration;
use xtask::gate::report::{command_label, timed_line};
use xtask::{Report, Status};

#[test]
fn the_timing_table_is_printed_as_log_lines_with_the_total_last() {
    let mut report = Report::default();
    report.start_clock();
    std::thread::sleep(Duration::from_millis(200));
    report.add("static", Status::Pass, "ok");
    report.note_time("lock wait (not in total)", 2.5);
    let lines = report.timing_lines();
    assert_eq!(lines.len(), 3, "{lines:?}");
    let seconds = |line: &str| -> f64 {
        let rest = line.strip_prefix("[time] ").expect("a [time] line");
        rest.split(' ').next().unwrap().parse().unwrap()
    };
    assert!(lines[0].ends_with(" s static"), "{lines:?}");
    assert!((0.2..5.0).contains(&seconds(&lines[0])), "{lines:?}");
    assert_eq!(lines[1], "[time] 2.5 s lock wait (not in total)");
    assert!(lines[2].ends_with(" s total"), "{lines:?}");
    assert!(seconds(&lines[2]) >= seconds(&lines[0]), "{lines:?}");
}

#[test]
fn a_command_line_names_the_command_and_its_checkout() {
    let dir = Path::new("/srv/jobs/g-1/src/.worktrees/gate-answer-0123456789ab");
    let label = command_label("cargo", &["test", "--workspace", "--release"], dir);
    assert_eq!(
        label,
        "cargo test --workspace --release (in gate-answer-0123456789ab)"
    );
    assert_eq!(timed_line(&label, 61.04), format!("[time] 61.0 s {label}"));
}
