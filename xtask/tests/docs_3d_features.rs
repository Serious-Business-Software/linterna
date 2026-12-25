//! The docs checks build `linterna` with its 3D features, so a page on 3D can show compiled code.

use std::path::PathBuf;
use xtask::docs::{Page, unique_temp};
use xtask::docs_blocks::check_blocks;
use xtask::docs_paths::check_paths;

/// A scratch code root whose `linterna` builds only with its 3D feature on.
struct Root {
    dir: PathBuf,
}

impl Root {
    fn new() -> Root {
        let dir = unique_temp("docs-3d-features");
        std::fs::create_dir_all(dir.join("crates/linterna/src")).unwrap();
        std::fs::write(
            dir.join("crates/linterna/Cargo.toml"),
            "[package]\nname = \"linterna\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[features]\nphysics3d = []\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("crates/linterna/src/lib.rs"),
            "pub mod physics3d {\n    const _: () = assert!(cfg!(feature = \"physics3d\"));\n    pub fn step() -> u32 { 3 }\n}\n",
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

fn page(info: &str, code: &str) -> Vec<Page> {
    vec![Page {
        rel: "build/x.md".to_string(),
        text: format!("---\ntitle: \"X\"\n---\n\n```{info}\n{code}\n```\n"),
    }]
}

#[test]
fn a_rust_block_can_use_an_optional_3d_module() {
    let root = Root::new();
    let r = check_blocks(
        &page("rust", "assert_eq!(linterna::physics3d::step(), 3);"),
        &root.dir,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
}

#[test]
fn a_fragment_can_name_an_optional_3d_path() {
    let root = Root::new();
    let found = check_paths(
        &page("rust,fragment", "let n = linterna::physics3d::step();"),
        &root.dir,
    );
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn the_3d_pages_are_a_group_between_building_and_agents() {
    let at = |name: &str| xtask::docs::GROUPS.iter().position(|g| *g == name);
    let three = at("3d").expect("3d is a page group");
    assert_eq!(at("build"), Some(three - 1));
    assert_eq!(at("agent"), Some(three + 1));
}
