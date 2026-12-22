//! `rust,fragment` blocks are not compiled, but every `linterna::` path inside them must resolve.

use std::path::PathBuf;
use xtask::docs::{Page, unique_temp};
use xtask::docs_paths::check_paths;

struct Root {
    dir: PathBuf,
}

impl Root {
    fn new() -> Root {
        let dir = unique_temp("docs-fragment");
        std::fs::create_dir_all(dir.join("crates/linterna/src")).unwrap();
        std::fs::write(
            dir.join("crates/linterna/Cargo.toml"),
            "[package]\nname = \"linterna\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/linterna/src/lib.rs"),
            "pub fn answer() -> u32 { 42 }\npub mod bindings { pub struct Action; }\n",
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

fn page(body: &str) -> Vec<Page> {
    vec![Page {
        rel: "build/x.md".to_string(),
        text: format!("---\ntitle: \"X\"\n---\n\n{body}"),
    }]
}

#[test]
fn fragment_paths_that_exist_pass() {
    let root = Root::new();
    let body = "```rust,fragment\nuse linterna::bindings::Action;\nlet n = linterna::answer();\nlet _ = self.x;\n```\n";
    assert_eq!(check_paths(&page(body), &root.dir), Vec::<String>::new());
}

#[test]
fn fragment_paths_that_do_not_exist_fail_with_their_line() {
    let root = Root::new();
    let body = "```rust,fragment\nuse linterna::bindings::Action;\nlet n = linterna::gone::thing();\n```\n";
    let found = check_paths(&page(body), &root.dir);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("build/x.md:7") && found[0].contains("linterna::gone::thing"),
        "{found:?}"
    );
}

#[test]
fn brace_imports_check_the_prefix_only() {
    let root = Root::new();
    let body = "```rust,fragment\nuse linterna::{bindings, answer};\nuse linterna::bindings::{Action};\n```\n";
    assert_eq!(check_paths(&page(body), &root.dir), Vec::<String>::new());
}
