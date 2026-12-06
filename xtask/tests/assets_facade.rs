//! A game built on the `linterna` facade gets a sprite table that imports through the facade, since it has no
//! direct dependency on the engine's `game` crate (F-82).

use std::path::PathBuf;
use xtask::assets::{Rgba, pack_game, png_bytes, rust_table, uses_facade};

fn game_dir(tag: &str, cargo: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("xtask-assets-facade-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("art")).unwrap();
    let img = Rgba {
        w: 4,
        h: 4,
        px: [9, 9, 9, 255].repeat(16),
    };
    std::fs::write(dir.join("art/hero.png"), png_bytes(&img).unwrap()).unwrap();
    let manifest = r#"{"images": {"hero": "art/hero.png"}, "clips": {"idle": {"frames": ["hero"], "ticks_per_frame": 4, "playback": "loop"}}}"#;
    std::fs::write(dir.join("assets.json"), manifest).unwrap();
    std::fs::write(dir.join("Cargo.toml"), cargo).unwrap();
    dir
}

#[test]
fn a_facade_game_imports_the_drawing_types_through_linterna() {
    let dir = game_dir(
        "facade",
        "[package]\nname = \"my-game\"\n\n[dependencies]\nlinterna = { path = \"../linterna\" }\n",
    );
    assert!(uses_facade(&dir));
    let table = rust_table(&pack_game(&dir).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        table.contains("use linterna::game::{Atlas, AtlasRect, AtlasSprite, SpriteId};"),
        "{table}"
    );
    assert!(
        table.contains("pub fn clip_idle() -> linterna::game::Clip {"),
        "{table}"
    );
    assert!(table.contains("linterna::game::Playback::Loop"), "{table}");
}

#[test]
fn an_engine_game_keeps_importing_the_game_crate() {
    let dir = game_dir(
        "engine",
        "[package]\nname = \"my-game\"\n\n[dependencies]\ngame = { path = \"../game\" }\nlinterna-extra = \"1\"\n",
    );
    assert!(!uses_facade(&dir));
    let table = rust_table(&pack_game(&dir).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        table.contains("use game::{Atlas, AtlasRect, AtlasSprite, SpriteId};"),
        "{table}"
    );
    assert!(table.contains("-> game::Clip {"), "{table}");
}
