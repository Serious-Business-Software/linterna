//! The generated `skeletons.rs` (skeletal animation contract, rule 29; the table half of test 30): packing a scratch
//! game writes one `LazyLock<SkeletonId>` per skeleton that binds to the game's atlas under `<skeleton>/`, a
//! `register()` for all of them, and a module of id constants per skeleton; `--check` reports a stale table, and a
//! game without skeletons gets none.

use devtools::assets::{Rgba, check_game, pack_game, png_bytes, write_game};
use devtools::skel_assets::constant_names;
use std::path::PathBuf;

const SKINS: &str = include_str!("data/spine/skins.json");
const ANIM: &str = include_str!("data/spine/anim_bones.json");

fn scratch(tag: &str, facade: bool) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("linterna-skel-table-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("art/hero/weapons")).expect("a scratch game");
    std::fs::create_dir_all(dir.join("src")).expect("src");
    let toml = if facade {
        "[dependencies]\nlinterna = { path = \"x\" }\n"
    } else {
        "[package]\n"
    };
    std::fs::write(dir.join("Cargo.toml"), toml).expect("toml");
    std::fs::write(dir.join("art/hero.json"), SKINS).expect("export");
    std::fs::write(dir.join("art/walker.json"), ANIM).expect("export");
    for image in ["body", "body_armor", "weapons/dagger", "weapons/sword"] {
        let png = png_bytes(&Rgba::new(2, 2)).expect("png");
        std::fs::write(dir.join(format!("art/hero/{image}.png")), png).expect("image");
    }
    let manifest = r#"{ "images": {}, "skeletons": {
        "hero": { "spine": "art/hero.json", "images": "art/hero", "scale": "2" },
        "walker": { "spine": "art/walker.json" }
    } }"#;
    std::fs::write(dir.join("assets.json"), manifest).expect("manifest");
    dir
}

#[test]
fn packing_writes_the_skeleton_table() {
    let dir = scratch("table", true);
    write_game(&dir, &pack_game(&dir).expect("packs")).expect("writes");
    let table = std::fs::read_to_string(dir.join("src/skeletons.rs")).expect("the table");
    for expected in [
        "use linterna::skel::{SkeletonData, SkeletonId};",
        "pub fn register() {\n    linterna::skel::register(*HERO);\n    linterna::skel::register(*WALKER);\n}",
        "super::sprites::ATLAS.sprite(&format!(\"{name}/{n}\"))",
        "pub static HERO: LazyLock<SkeletonId> =\n    LazyLock::new(|| load(\"hero\", include_str!(\"skeletons/hero.skel.json\")));",
        "pub mod hero {",
        "pub static BODY: LazyLock<linterna::skel::BoneId> =\n            LazyLock::new(|| super::super::HERO.data().bone(\"body\").expect(\"generated\"));",
        "pub static WALK: LazyLock<linterna::skel::AnimId> =",
        "super::super::WALKER.data().event(\"step\")",
    ] {
        assert!(table.contains(expected), "{expected}\n---\n{table}");
    }
    assert!(!table.contains("pub mod ik"), "no empty modules: {table}");
    assert!(check_game(&dir).expect("checks").is_empty());
    std::fs::write(dir.join("src/skeletons.rs"), table.replace("WALK", "RUN")).expect("edit");
    let stale = check_game(&dir).expect("checks");
    assert!(
        stale.iter().any(|s| s.ends_with("skeletons.rs")),
        "{stale:?}"
    );
    std::fs::write(dir.join("assets.json"), r#"{ "images": {} }"#).expect("manifest");
    let stale = check_game(&dir).expect("checks");
    assert!(
        stale.iter().any(|s| s.ends_with("skeletons.rs")),
        "a leftover table: {stale:?}"
    );
    write_game(&dir, &pack_game(&dir).expect("packs")).expect("writes");
    assert!(!dir.join("src/skeletons.rs").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_game_without_the_facade_uses_the_skel_crate() {
    let dir = scratch("plain", false);
    write_game(&dir, &pack_game(&dir).expect("packs")).expect("writes");
    let table = std::fs::read_to_string(dir.join("src/skeletons.rs")).expect("the table");
    assert!(
        table.contains("use skel::{SkeletonData, SkeletonId};")
            && table.contains("LazyLock<skel::BoneId>"),
        "{table}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn constant_names_are_identifiers() {
    let names = ["walk", "Left Arm", "left-arm", "2nd", "", "_"];
    assert_eq!(
        constant_names(&names),
        ["WALK", "LEFT_ARM", "LEFT_ARM_2", "_2ND", "__4", "__"]
    );
    assert_eq!(constant_names(&["b_2", "b", "b"]), ["B_2", "B", "B_2_"]);
}
