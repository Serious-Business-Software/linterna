//! `cargo xtask docs check`: code blocks marked `sh run` are executed and `rust` blocks are compiled.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use xtask::docs::Page;
use xtask::docs_blocks::check_blocks;

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A scratch code root with a tiny `linterna` crate, removed when dropped.
struct Root {
    dir: PathBuf,
}

impl Root {
    fn new(name: &str) -> Root {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("docs-blocks-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("crates/linterna/src")).unwrap();
        std::fs::write(
            dir.join("crates/linterna/Cargo.toml"),
            "[package]\nname = \"linterna\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/linterna/src/lib.rs"),
            "pub fn answer() -> u32 { 42 }\n",
        )
        .unwrap();
        Root { dir }
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn pages(info: &str, code: &str) -> Vec<Page> {
    vec![Page {
        rel: "build/x.md".to_string(),
        text: format!("---\ntitle: \"X\"\n---\n\n```{info}\n{code}\n```\n"),
    }]
}

#[test]
fn runs_marked_sh_block() {
    let root = Root::new("run");
    let r = check_blocks(&pages("sh run", "echo hi > marker.txt"), &root.dir);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(root.dir.join("marker.txt").exists());
}

#[test]
fn fails_on_nonzero_exit() {
    let root = Root::new("fail");
    let r = check_blocks(&pages("sh run", "exit 3"), &root.dir);
    assert!(
        r.problems
            .iter()
            .any(|p| p.contains("build/x.md:5") && p.contains("exit")),
        "{:?}",
        r.problems
    );
}

#[test]
fn lists_unchecked() {
    let root = Root::new("unchecked");
    let r = check_blocks(&pages("sh", "touch should_not_exist"), &root.dir);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(
        r.unchecked.iter().any(|u| u.contains("build/x.md:5")),
        "{:?}",
        r.unchecked
    );
    assert!(!root.dir.join("should_not_exist").exists());
}

#[test]
fn compiles_rust_block() {
    let root = Root::new("rust");
    let ok = check_blocks(
        &pages("rust", "assert_eq!(linterna::answer(), 42);"),
        &root.dir,
    );
    assert!(ok.problems.is_empty(), "{:?}", ok.problems);
    let bad = check_blocks(&pages("rust", "linterna::no_such_fn();"), &root.dir);
    assert!(
        bad.problems.iter().any(|p| p.contains("build/x.md:5")),
        "{:?}",
        bad.problems
    );
}
