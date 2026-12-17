//! Skeletons in `assets.json` (skeletal animation contract, rule 29; the packing half of test 30): on a scratch game,
//! packing imports a Spine export to `src/skeletons/<name>.skel.json`, packs each image the skeleton names as
//! `<skeleton>/<image>` without a sprite constant, and `--check` reports a changed export, a missing image names
//! the attachment and the expected path, and an unknown or doubled source is refused.

use devtools::assets::{Rgba, check_game, pack_game, png_bytes, read_manifest, write_game};
use devtools::skel_import::spine::import;
use std::path::{Path, PathBuf};

const SKINS: &str = include_str!("data/spine/skins.json");

fn scratch(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("linterna-skel-assets-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("art/hero/weapons")).expect("a scratch game");
    std::fs::create_dir_all(dir.join("src")).expect("src");
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"scratch\"\n").expect("toml");
    std::fs::write(dir.join("art/hero.json"), SKINS).expect("export");
    for (image, w, h) in [
        ("body", 4, 6),
        ("body_armor", 5, 6),
        ("weapons/dagger", 2, 7),
        ("weapons/sword", 3, 9),
    ] {
        let png = png_bytes(&Rgba::new(w, h)).expect("png");
        std::fs::write(dir.join(format!("art/hero/{image}.png")), png).expect("image");
    }
    let manifest = r#"{
        "images": { "dot": "art/hero/body.png" },
        "skeletons": { "hero": { "spine": "art/hero.json", "images": "art/hero", "scale": "2" } }
    }"#;
    std::fs::write(dir.join("assets.json"), manifest).expect("manifest");
    dir
}

fn manifest_with(dir: &Path, skeleton: &str) {
    let text = format!(r#"{{ "images": {{}}, "skeletons": {{ "hero": {skeleton} }} }}"#);
    std::fs::write(dir.join("assets.json"), text).expect("manifest");
}

#[test]
fn packing_imports_and_packs_skeletons() {
    let dir = scratch("pack");
    let packed = pack_game(&dir).expect("packs");
    let names: Vec<&str> = packed.sprites.iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "dot",
            "hero/body",
            "hero/body_armor",
            "hero/weapons/dagger",
            "hero/weapons/sword"
        ]
    );
    assert_eq!(packed.rects[3][3..], [2, 7]);
    write_game(&dir, &packed).expect("writes");
    let json =
        std::fs::read_to_string(dir.join("src/skeletons/hero.skel.json")).expect("the skeleton");
    assert_eq!(json, import(SKINS, "hero", "2", &[]).expect("imports").json);
    let table = std::fs::read_to_string(dir.join("src/sprites.rs")).expect("the table");
    assert!(
        table.contains("AtlasSprite::new(\"hero/weapons/sword\", 4, 1)"),
        "{table}"
    );
    assert!(
        table.contains("pub const DOT: SpriteId") && !table.contains("pub const HERO"),
        "{table}"
    );
    assert!(check_game(&dir).expect("checks").is_empty());
    let changed = SKINS.replacen("\"length\": 30", "\"length\": 31", 1);
    assert_ne!(changed, SKINS, "the export has a length to change");
    std::fs::write(dir.join("art/hero.json"), changed).expect("export");
    let stale = check_game(&dir).expect("checks");
    assert!(
        stale.iter().any(|s| s.ends_with("hero.skel.json")),
        "{stale:?}"
    );
    std::fs::write(dir.join("src/skeletons/old.skel.json"), "{}").expect("a leftover");
    manifest_with(
        &dir,
        r#"{ "spine": "art/hero.json", "images": "art/hero", "scale": "2" }"#,
    );
    let stale = check_game(&dir).expect("checks");
    assert!(
        stale.iter().any(|s| s.ends_with("old.skel.json")),
        "{stale:?}"
    );
    write_game(&dir, &pack_game(&dir).expect("packs")).expect("writes");
    assert!(!dir.join("src/skeletons/old.skel.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn broken_skeleton_entries_are_refused() {
    let dir = scratch("broken");
    std::fs::remove_file(dir.join("art/hero/weapons/dagger.png")).expect("remove");
    let e = format!("{:#}", pack_game(&dir).expect_err("a missing image"));
    assert!(
        e.contains("needs the image art/hero/weapons/dagger.png") && e.contains("dagger"),
        "{e}"
    );
    let cases = [
        (r#"{ "images": "art/hero" }"#, "exactly one"),
        (
            r#"{ "spine": "art/hero.json", "path": "art/hero.json" }"#,
            "exactly one",
        ),
        (r#"{ "dragonbones": "art/hero.json" }"#, "DragonBones"),
        (
            r#"{ "path": "art/hero.json", "scale": "2" }"#,
            "only to an import",
        ),
        (r#"{ "spine": "art/nobody.json" }"#, "nobody.json"),
        (
            r#"{ "spine": "art/hero.json", "images": "art/hero", "colour": 1 }"#,
            "colour",
        ),
    ];
    for (entry, problem) in cases {
        manifest_with(&dir, entry);
        let e = format!("{:#}", pack_game(&dir).expect_err(problem));
        assert!(e.contains(problem), "{problem}: {e}");
    }
    assert!(read_manifest(r#"{"images": {}, "skeletons": {"Hero": {"path": "a"}}}"#).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
