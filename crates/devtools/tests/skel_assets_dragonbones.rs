//! DragonBones skeletons in `assets.json` (skeletal animation contract, rule 29; test 30 for DragonBones): on a
//! scratch game, a `"dragonbones"` entry imports the export with each image's size read from its PNG, writes the
//! same `.skel.json` the reader gives, and packs the images; a missing image is an error naming it.

use devtools::assets::{Rgba, check_game, pack_game, png_bytes, write_game};
use devtools::skel_import::dragonbones::import;
use std::path::PathBuf;

const SETUP: &str = include_str!("data/dragonbones/setup_ske.json");

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-skel-db-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("art/hero/parts")).expect("a scratch game");
    std::fs::create_dir_all(dir.join("src")).expect("src");
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"scratch\"\n").expect("toml");
    std::fs::write(dir.join("art/hero_ske.json"), SETUP).expect("export");
    let images = [
        ("leg", 20, 10),
        ("parts/body", 16, 40),
        ("head", 20, 10),
        ("head_hurt", 20, 10),
        ("hat", 20, 10),
        ("head_red", 20, 10),
        ("head_red_hurt", 20, 10),
    ];
    for (image, w, h) in images {
        let png = png_bytes(&Rgba::new(w, h)).expect("png");
        std::fs::write(dir.join(format!("art/hero/{image}.png")), png).expect("image");
    }
    let manifest = r#"{
        "images": {},
        "skeletons": { "hero": { "dragonbones": "art/hero_ske.json", "images": "art/hero", "scale": "0.5" } }
    }"#;
    std::fs::write(dir.join("assets.json"), manifest).expect("manifest");
    dir
}

#[test]
fn a_dragonbones_entry_imports_with_sizes_from_its_images() {
    let dir = scratch("pack");
    let packed = pack_game(&dir).expect("packs");
    let names: Vec<&str> = packed.sprites.iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "hero/hat",
            "hero/head",
            "hero/head_hurt",
            "hero/head_red",
            "hero/head_red_hurt",
            "hero/leg",
            "hero/parts/body"
        ]
    );
    write_game(&dir, &packed).expect("writes");
    let json =
        std::fs::read_to_string(dir.join("src/skeletons/hero.skel.json")).expect("the skeleton");
    let size = |path: &str| {
        Some(if path == "parts/body" {
            (16, 40)
        } else {
            (20, 10)
        })
    };
    assert_eq!(
        json,
        import(SETUP, "hero", "0.5", &[], &size)
            .expect("imports")
            .json
    );
    assert!(check_game(&dir).expect("checks").is_empty());
    std::fs::remove_file(dir.join("art/hero/parts/body.png")).expect("remove");
    let e = format!("{:#}", pack_game(&dir).expect_err("a missing image"));
    assert!(
        e.contains("skeleton hero") && e.contains("no size for image \"parts/body\""),
        "{e}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
