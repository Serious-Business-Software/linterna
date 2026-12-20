//! MD-2, conformance test 1: logical paths follow contract rule 2.

use content::{ContentError, LogicalPath};
use proptest::prelude::*;

fn problem(text: &str) -> String {
    match LogicalPath::new(text) {
        Err(ContentError::Path { path, problem }) => {
            assert_eq!(path, text);
            problem
        }
        other => panic!("{text:?} was accepted: {other:?}"),
    }
}

#[test]
fn accepts_plain_lowercase_paths() {
    for ok in [
        "a",
        "levels/cave.json",
        "art/hero_2.png",
        "mods/spawner.wasm",
        "a.b.c/d-e_f/0.txt",
        "con-trol/comet.png",
        "com0.png",
        "lpt10/x",
    ] {
        let p = LogicalPath::new(ok).unwrap();
        assert_eq!(p.as_str(), ok);
    }
    assert_eq!(
        LogicalPath::new("art/hero.png").unwrap().extension(),
        Some("png")
    );
    assert_eq!(LogicalPath::new("art.d/readme").unwrap().extension(), None);
    let p = LogicalPath::new("levels/a.json").unwrap();
    assert!(p.is_under("") && p.is_under("levels") && p.is_under("levels/"));
    assert!(!LogicalPath::new("levels.json").unwrap().is_under("levels"));
}

#[test]
fn refuses_each_broken_rule_by_name() {
    assert!(problem("").contains("empty"));
    assert!(problem("/a").contains("empty component"));
    assert!(problem("a/").contains("empty component"));
    assert!(problem("a//b").contains("empty component"));
    assert!(problem(".").contains("not allowed"));
    assert!(problem("..").contains("not allowed"));
    assert!(problem("a/../b").contains("not allowed"));
    assert!(problem("a\\b").contains("character"));
    assert!(problem("a:b").contains("character"));
    assert!(problem("C:/x").contains("uppercase"));
    assert!(problem("c:/x").contains("character"));
    assert!(problem("Art/hero.png").contains("use lowercase"));
    assert!(problem(".hidden").contains("starts with `.`"));
    assert!(problem("a/.git/config").contains("starts with `.`"));
    assert!(problem("a/b.").contains("ends with `.`"));
    assert!(problem("con").contains("reserved"));
    assert!(problem("nul.txt").contains("reserved"));
    assert!(problem("x/com1.png").contains("reserved"));
    assert!(problem("lpt9").contains("reserved"));
    assert!(problem("pack.json").contains("manifest"));
    assert!(problem(&"a".repeat(65)).contains("longer than 64"));
    assert!(problem(&vec!["a"; 17].join("/")).contains("more than 16"));
    assert!(problem(&vec!["abcdefghij"; 19].join("/")).contains("longer than 200"));
    assert!(problem("caf\u{e9}.png").contains("character"));
    assert!(problem("a b").contains("character"));
    assert!(problem("a\0b").contains("character"));
}

#[test]
fn a_pack_json_below_the_root_is_an_ordinary_file() {
    assert!(LogicalPath::new("extra/pack.json").is_ok());
}

proptest! {
    #[test]
    fn no_accepted_path_escapes(text in "[a-zA-Z0-9_./\\\\:-]{0,40}") {
        if let Ok(p) = LogicalPath::new(&text) {
            prop_assert!(!p.as_str().starts_with('/'));
            prop_assert!(p.as_str().split('/').all(|c| c != ".." && c != "." && !c.is_empty()));
            prop_assert!(!p.as_str().contains('\\') && !p.as_str().contains(':'));
        }
    }
}
