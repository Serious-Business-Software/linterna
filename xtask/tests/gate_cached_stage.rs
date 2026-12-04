use std::path::Path;
use xtask::gate::parallel::{STAGE, stage, target};

fn checks(active: &[(&str, bool)]) -> Vec<(String, bool)> {
    active
        .iter()
        .map(|(id, on)| (id.to_string(), *on))
        .collect()
}

#[test]
fn the_cached_stage_needs_the_cache_and_every_parallel_check() {
    let all = checks(&[("static", true), ("red_green", true), ("tests", true)]);
    assert!(stage(true, &all));
    assert!(
        !stage(false, &all),
        "a local or uncached gate stays sequential"
    );
    for missing in STAGE {
        let partial: Vec<(String, bool)> = all
            .iter()
            .map(|(id, on)| (id.clone(), *on && id != missing))
            .collect();
        assert!(!stage(true, &partial), "{missing} was not required");
    }
}

#[test]
fn each_parallel_job_gets_its_own_target() {
    let cw = Path::new("/work/candidate");
    let paths: Vec<_> = STAGE.iter().map(|id| target(cw, id)).collect();
    assert_eq!(paths.len(), 3);
    for (i, path) in paths.iter().enumerate() {
        for other in paths.iter().skip(i + 1) {
            assert_ne!(path, other);
        }
    }
    assert_eq!(target(cw, "static"), cw.join("target/static"));
    assert_eq!(target(cw, "red_green"), cw.join("target/red_green"));
}
