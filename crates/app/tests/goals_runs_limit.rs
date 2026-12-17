//! Review fix: `goals evaluate --runs` takes 1 to 1,000,000 (contract rule 2).

use app::cli::Tool;
use clap::Parser;

#[test]
fn runs_out_of_range_is_refused_by_the_command_line() {
    for runs in ["0", "1000001"] {
        let parsed = Tool::try_parse_from([
            "linterna",
            "goals",
            "evaluate",
            "x.goals.json",
            "--runs",
            runs,
        ]);
        let error = parsed
            .err()
            .unwrap_or_else(|| panic!("--runs {runs} was accepted"))
            .to_string();
        assert!(error.contains("--runs"), "{error}");
    }
    assert!(
        Tool::try_parse_from([
            "linterna",
            "goals",
            "evaluate",
            "x.goals.json",
            "--runs",
            "1000000"
        ])
        .is_ok()
    );
}
