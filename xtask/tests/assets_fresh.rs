//! `cargo xtask assets` writes a game's packed pages and sprite table, and a check finds them stale when the inputs
//! change. The last test holds every committed game to its inputs.

use std::path::{Path, PathBuf};
use xtask::assets::{
    Rgba, check_game, games, pack_game, png_bytes, read_png, rust_table, write_game,
};

fn solid(path: &Path, w: u32, h: u32, c: [u8; 4]) {
    let img = Rgba {
        w,
        h,
        px: c.repeat((w * h) as usize),
    };
    std::fs::write(path, png_bytes(&img).unwrap()).unwrap();
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-assets-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A crate with a 6x5 `player` and an 8x4 `walk` strip of two 4x4 frames.
fn temp_game(tag: &str) -> PathBuf {
    let dir = temp_dir(tag);
    std::fs::create_dir_all(dir.join("art")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    solid(&dir.join("art/player.png"), 6, 5, [200, 30, 30, 255]);
    solid(&dir.join("art/walk.png"), 8, 4, [10, 200, 30, 128]);
    let manifest = r#"{"images": {"player": "art/player.png", "walk": {"path": "art/walk.png", "frame": [4, 4]}}}"#;
    std::fs::write(dir.join("assets.json"), manifest).unwrap();
    dir
}

#[test]
fn the_table_names_every_image_and_frame() {
    let dir = temp_game("table");
    let p = pack_game(&dir).unwrap();
    assert_eq!(
        p.sprites,
        vec![("player".to_string(), 0, 1), ("walk".to_string(), 1, 2)]
    );
    assert_eq!(
        p.rects,
        vec![[0, 1, 1, 6, 5], [0, 8, 1, 4, 4], [0, 13, 1, 4, 4]]
    );
    assert_eq!(p.pages.len(), 1);
    let page = &p.pages[0];
    assert_eq!(
        [page.w, page.h],
        [32, 8],
        "the smallest powers of two that hold it"
    );
    let px = |x: u32, y: u32| page.px[((y * page.w + x) * 4) as usize..][..4].to_vec();
    assert_eq!(px(0, 0), [0, 0, 0, 0], "padding");
    assert_eq!(px(1, 1), [200, 30, 30, 255]);
    assert_eq!(px(7, 1), [0, 0, 0, 0], "padding");
    assert_eq!(px(8, 1), [10, 200, 30, 128]);
    let text = rust_table(&p);
    for line in [
        "pub static ATLAS: Atlas = Atlas {",
        "include_bytes!(\"../packed/page-0.png\")",
        "AtlasRect::new(0, 1, 1, 6, 5)",
        "AtlasSprite::new(\"walk\", 1, 2)",
        "pub const PLAYER: SpriteId = SpriteId::new(&ATLAS, 0);",
        "pub const WALK: SpriteId = SpriteId::new(&ATLAS, 1);",
    ] {
        assert!(text.contains(line), "{line} in\n{text}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_written_game_checks_clean_and_an_edited_image_is_stale() {
    let dir = temp_game("fresh");
    assert!(!check_game(&dir).unwrap().is_empty(), "nothing written yet");
    write_game(&dir, &pack_game(&dir).unwrap()).unwrap();
    assert_eq!(check_game(&dir).unwrap(), Vec::<String>::new());
    assert_eq!(
        read_png(&dir.join("packed/page-0.png")).unwrap(),
        pack_game(&dir).unwrap().pages[0]
    );
    let text = std::fs::read_to_string(dir.join("src/sprites.rs")).unwrap();
    assert_eq!(text, rust_table(&pack_game(&dir).unwrap()));

    solid(&dir.join("art/player.png"), 6, 5, [201, 30, 30, 255]);
    let stale = check_game(&dir).unwrap();
    assert!(stale.iter().any(|s| s.contains("page-0.png")), "{stale:?}");

    write_game(&dir, &pack_game(&dir).unwrap()).unwrap();
    std::fs::write(dir.join("src/sprites.rs"), "// edited\n").unwrap();
    let stale = check_game(&dir).unwrap();
    assert!(stale.iter().any(|s| s.contains("sprites.rs")), "{stale:?}");

    write_game(&dir, &pack_game(&dir).unwrap()).unwrap();
    std::fs::write(dir.join("packed/page-1.png"), b"left over").unwrap();
    let stale = check_game(&dir).unwrap();
    assert!(stale.iter().any(|s| s.contains("page-1.png")), "{stale:?}");
    write_game(&dir, &pack_game(&dir).unwrap()).unwrap();
    assert!(!dir.join("packed/page-1.png").exists(), "write removes it");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn games_are_the_crates_with_a_manifest() {
    let root = temp_dir("games");
    for name in ["b", "a", "c"] {
        std::fs::create_dir_all(root.join("crates").join(name)).unwrap();
    }
    std::fs::write(root.join("crates/b/assets.json"), "{}").unwrap();
    std::fs::write(root.join("crates/a/assets.json"), "{}").unwrap();
    let found = games(&root).unwrap();
    assert_eq!(found, vec![root.join("crates/a"), root.join("crates/b")]);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn every_committed_pack_matches_its_inputs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for dir in games(root).unwrap() {
        let stale = check_game(&dir).unwrap();
        assert!(
            stale.is_empty(),
            "{}: {stale:?}; run `cargo xtask assets`",
            dir.display()
        );
    }
}
