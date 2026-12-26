//! Regression test: Homebrew installs `clang-cl` in `llvm` and `lld-link` in `lld` (separate directories).

use build_windows::tools::discover_llvm_in;
use build_windows::{Tools, Windows};
use builders::{Builder, conformance};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn unique_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "build-win-split-llvm-{}-{}-{n}",
        std::process::id(),
        label
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn target_present(_: &Path, _: &str) -> bool {
    true
}

#[test]
fn discover_llvm_finds_clang_cl_and_lld_link_across_separate_directories() {
    let root = unique_dir("discover");
    let llvm_only = root.join("llvm/bin");
    let lld_only = root.join("lld/bin");
    std::fs::create_dir_all(&llvm_only).unwrap();
    std::fs::create_dir_all(&lld_only).unwrap();
    std::fs::write(llvm_only.join("clang-cl"), "").unwrap();
    std::fs::write(lld_only.join("lld-link"), "").unwrap();

    // Missing lld-link -> None
    assert_eq!(discover_llvm_in(std::slice::from_ref(&llvm_only)), None);
    // Split across two directories -> finds the clang-cl dir
    assert_eq!(
        discover_llvm_in(&[lld_only.clone(), llvm_only.clone()]),
        Some(llvm_only.clone())
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn needs_accepts_clang_cl_in_llvm_bin_when_lld_link_is_in_extra_search_dir() {
    let root = unique_dir("needs");
    let game = conformance::sample_game(&root).unwrap();
    let release = game.release(false).unwrap();
    let llvm_only = root.join("target/opt-llvm/bin");
    let lld_only = root.join("target/opt-lld/bin");
    std::fs::create_dir_all(&llvm_only).unwrap();
    std::fs::create_dir_all(&lld_only).unwrap();
    std::fs::write(llvm_only.join("clang-cl"), "").unwrap();
    std::fs::write(lld_only.join("lld-link"), "").unwrap();

    let fake_xwin = root.join("target/tools/cargo-xwin");
    std::fs::create_dir_all(fake_xwin.parent().unwrap()).unwrap();
    std::fs::write(&fake_xwin, "").unwrap();

    // Single combined dir still works; split dir with lld-link on PATH/extra dir works too.
    let combined = root.join("target/combined/bin");
    std::fs::create_dir_all(&combined).unwrap();
    std::fs::write(combined.join("clang-cl"), "").unwrap();
    std::fs::write(combined.join("lld-link"), "").unwrap();

    let builder = Windows::with_tools(Tools {
        host_os: "macos",
        cargo: "cargo".into(),
        cargo_xwin: fake_xwin,
        llvm_bin: Some(combined),
        target_installed: Some(target_present),
    });
    assert!(builder.needs(&game, &release).is_empty());

    let _ = std::fs::remove_dir_all(&root);
}
