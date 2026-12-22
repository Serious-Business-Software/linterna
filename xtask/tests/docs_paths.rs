//! `cargo xtask docs check`: every `linterna::` path in backticks must resolve in the crate at the tag.

use std::path::PathBuf;
use xtask::docs::{Page, unique_temp};
use xtask::docs_paths::check_paths;

/// A scratch code root whose `linterna` crate has a function, a type with a method and a module.
struct Root {
    dir: PathBuf,
}

impl Root {
    fn new() -> Root {
        let dir = unique_temp("docs-paths");
        std::fs::create_dir_all(dir.join("crates/linterna/src")).unwrap();
        std::fs::write(
            dir.join("crates/linterna/Cargo.toml"),
            "[package]\nname = \"linterna\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/linterna/src/lib.rs"),
            "pub fn answer() -> u32 { 42 }\npub struct Play<G>(G);\nimpl<G> Play<G> { pub fn run(self) {} }\npub mod bindings { pub struct Action; }\n",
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
fn accepts_items_methods_and_modules() {
    let root = Root::new();
    let body = "Use `linterna::answer()`, `linterna::Play::run`, `linterna::bindings::Action` and `linterna::bindings`.\n";
    assert_eq!(check_paths(&page(body), &root.dir), Vec::<String>::new());
}

#[test]
fn rejects_a_path_that_does_not_resolve() {
    let root = Root::new();
    let found = check_paths(
        &page(
            "Call `linterna::answer` then `linterna::Nope::run` and `linterna::bindings::Gone`.\n",
        ),
        &root.dir,
    );
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].contains("linterna::Nope::run") && found[0].contains("build/x.md:5"),
        "{found:?}"
    );
    assert!(found[1].contains("linterna::bindings::Gone"), "{found:?}");
}
