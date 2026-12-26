//! A game for a handheld gets a sprite table that builds without the facade, even when it has the facade for its window.

use std::path::PathBuf;
use xtask::assets::{Rgba, pack_game, png_bytes, rust_table};

/// The table of a game with one image and these dependencies. Each caller names its own folder.
fn table(name: &str, dependencies: &str) -> String {
    let id = std::process::id();
    let dir: PathBuf = std::env::temp_dir().join(format!("xtask-assets-handheld-{name}-{id}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (w, h) = (4, 4);
    let px = [9, 9, 9, 255].repeat(16);
    std::fs::write(dir.join("fish.png"), png_bytes(&Rgba { w, h, px }).unwrap()).unwrap();
    std::fs::write(
        dir.join("assets.json"),
        r#"{"images": {"fish": "fish.png"}}"#,
    )
    .unwrap();
    let cargo = format!("[package]\nname = \"my-game\"\n\n[dependencies]\n{dependencies}\n");
    std::fs::write(dir.join("Cargo.toml"), cargo).unwrap();
    let table = rust_table(&pack_game(&dir).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
    table
}

#[test]
fn a_handheld_game_imports_through_the_handheld_crate() {
    let import = "use handheld::game::{Atlas, AtlasRect, AtlasSprite, SpriteId};";
    let handheld = "handheld = { path = \"../handheld\" }";
    let facade = "linterna = { path = \"../linterna\", optional = true }";
    let both = format!("{handheld}\n{facade}");
    for (name, dependencies) in [("alone", handheld), ("both", &both)] {
        let table = table(name, dependencies);
        assert!(table.contains(import), "{table}");
    }
    assert!(table("neither", facade).contains("use linterna::game::{Atlas"));
}
