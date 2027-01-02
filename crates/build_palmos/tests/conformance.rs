use build_palmos::PalmOs;
use builders::{Builder, conformance};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "linterna_build_palmos_{}_{}_{}",
        std::process::id(),
        seq,
        label
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn platform_name_is_palmos() {
    let builder = PalmOs;
    assert_eq!(builder.platform(), "palmos");
}

#[test]
fn passes_builder_conformance_checks() {
    let dir = temp_dir("conformance");
    let game = conformance::sample_game(&dir).expect("write sample game");
    conformance::check(&PalmOs, &game).expect("PalmOs builder conforms");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn build_reports_stage2_not_wired_error() {
    let dir = temp_dir("build_err");
    let game = conformance::sample_game(&dir).expect("write sample game");
    let release = game.release(false).expect("unsigned release");
    let out = dir.join("out");
    fs::create_dir_all(&out).expect("create out dir");
    let err = PalmOs
        .build(&game, &release, &out)
        .expect_err("stage 1a skeleton does not emit .prc yet");
    assert!(
        err.to_string().contains("coin_rush"),
        "error should name the game package: {err}"
    );
    let _ = fs::remove_dir_all(&dir);
}
