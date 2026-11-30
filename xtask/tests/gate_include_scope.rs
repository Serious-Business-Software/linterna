mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::include_escapes;
use xtask::{Report, Status, Tier};

#[test]
fn includes_inside_the_crate_are_fine() {
    let ok = [
        (
            "xtask/src/gate/mod.rs",
            r#"const R: &str = include_str!("../../registry.json");"#,
        ),
        (
            "crates/sim/src/a.rs",
            r#"static B: &[u8] = include_bytes!( "data/b.bin" );"#,
        ),
        (
            "crates/sim/src/x/a.rs",
            r#"const S: &str = include_str!("../../../sim/src/s.txt");"#,
        ),
        (
            "crates/fixed/src/lib.rs",
            r#"// include_str!("../../render/x") in a comment"#,
        ),
        (
            "crates/replay/src/lib.rs",
            r#"const S: &str = "include_str!(\"/etc/passwd\")";"#,
        ),
        (
            "crates/render/src/lib.rs",
            r#"const S: &str = include_str!("../../../docs/a.md");"#,
        ),
    ];
    for (file, text) in ok {
        assert_eq!(include_escapes(file, text), Vec::<String>::new(), "{file}");
    }
}

#[test]
fn includes_that_leave_a_determinism_crate_are_violations() {
    let bad = [
        (
            "crates/sim/src/a.rs",
            r#"const S: &str = include_str!("../../render/src/x.wgsl");"#,
        ),
        (
            "crates/sim/src/a.rs",
            r#"const S: &str = include_str!("../../../README.md");"#,
        ),
        (
            "crates/fixed/src/a.rs",
            r#"const S: &[u8] = include_bytes!("/etc/hosts");"#,
        ),
        (
            "crates/replay/src/a.rs",
            r#"const S: &str = include_str!(concat!("a", ".txt"));"#,
        ),
        (
            "crates/sim/src/a.rs",
            r#"const S: &str = include_str!(env!("X"));"#,
        ),
        (
            "crates/sim/src/a.rs",
            r#"macro_rules! m { ($p:expr) => { include_str!($p) } }"#,
        ),
        ("crates/sim/src/a.rs", r#"use std::include_str as inc;"#),
        (
            "crates/sim/src/a.rs",
            r#"const S: &str = std::include_str!("../../../docs/x.md");"#,
        ),
        (
            "crates/sim/src/a.rs",
            r#"const S: &str = include_str!(r"../../render/x");"#,
        ),
        (
            "xtask/src/a.rs",
            r#"const S: &str = include_str!("../../docs/a.md");"#,
        ),
        (
            "crates/sim/src/a.rs",
            r#"const S: &str = include_str!("x\u{2f}..\u{2f}..\u{2f}..\u{2f}docs\u{2f}a.md");"#,
        ),
        ("crates/sim/src/a.rs", "const S: &str = \"unterminated;"),
    ];
    for (file, text) in bad {
        let found = include_escapes(file, text);
        assert_eq!(found.len(), 1, "{file}: {text}: {found:?}");
        assert!(found[0].starts_with(file), "{found:?}");
    }
}

#[test]
fn the_report_escapes_newlines_and_carriage_returns_in_details() {
    let repo = TempRepo::new();
    let mut report = Report::default();
    report.add("a", Status::Fail, "one\ntwo\r\nthree | four");
    let path = repo.path.join("r.md");
    report.write(&path, Tier::Step).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("| a | FAIL | one\\ntwo\\r\\nthree \\| four |"),
        "{text}"
    );
    assert!(!text.contains("one\ntwo"), "{text}");
}
