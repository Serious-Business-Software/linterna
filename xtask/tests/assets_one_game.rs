//! `cargo xtask assets <game>` packs one game and leaves every other game's files alone, and repacking never
//! rewrites a page whose pixels are unchanged, so a committed page keeps its bytes even when another encoder made it.

use std::path::{Path, PathBuf};
use xtask::assets::{Games, Rgba, choose, pack_game, png_bytes, run, select, write_game};

fn solid(path: &Path, w: u32, h: u32, c: [u8; 4]) {
    let img = Rgba {
        w,
        h,
        px: c.repeat((w * h) as usize),
    };
    std::fs::write(path, png_bytes(&img).unwrap()).unwrap();
}

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-one-game-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A game crate at `dir` with one 4x3 image.
fn make_game(dir: &Path, colour: [u8; 4]) {
    std::fs::create_dir_all(dir.join("art")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    solid(&dir.join("art/hero.png"), 4, 3, colour);
    std::fs::write(
        dir.join("assets.json"),
        r#"{"images": {"hero": "art/hero.png"}}"#,
    )
    .unwrap();
}

/// The same pixels as `page`, encoded another way (a text chunk and another compression level), so the bytes differ.
fn reencoded(page: &Rgba) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, page.w, page.h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Best);
    encoder
        .add_text_chunk("Software".to_string(), "another encoder".to_string())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&page.px).unwrap();
    writer.finish().unwrap();
    out
}

#[test]
fn naming_a_game_packs_only_that_game() {
    let root = temp_root("named");
    make_game(&root.join("crates/alpha"), [200, 10, 10, 255]);
    make_game(&root.join("crates/beta"), [10, 200, 10, 255]);
    assert!(run(&root, Games::Named("alpha"), false).unwrap());
    assert!(root.join("crates/alpha/packed/page-0.png").is_file());
    assert!(root.join("crates/alpha/src/sprites.rs").is_file());
    assert!(!root.join("crates/beta/packed").exists(), "beta untouched");
    assert!(!root.join("crates/beta/src/sprites.rs").exists());
    assert!(!run(&root, Games::All, true).unwrap(), "beta is stale");
    assert!(run(&root, Games::Named("alpha"), true).unwrap());
    assert!(run(&root, Games::All, false).unwrap());
    assert!(run(&root, Games::All, true).unwrap());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_name_is_a_crate_under_crates_or_a_crate_folder() {
    let root = temp_root("select");
    make_game(&root.join("crates/alpha"), [200, 10, 10, 255]);
    make_game(&root.join("crates/beta"), [10, 200, 10, 255]);
    std::fs::create_dir_all(root.join("crates/gamma")).unwrap();
    assert_eq!(
        select(&root, Games::Named("beta")).unwrap(),
        vec![root.join("crates/beta")]
    );
    let outside = root.join("elsewhere/mine");
    make_game(&outside, [1, 2, 3, 255]);
    let name = outside.to_str().unwrap();
    assert_eq!(select(&root, Games::Named(name)).unwrap(), vec![outside]);
    let err = select(&root, Games::Named("gamma"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("alpha, beta"), "{err}");
    assert_eq!(
        select(&root, Games::All).unwrap(),
        vec![root.join("crates/alpha"), root.join("crates/beta")]
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn writing_needs_a_name_or_all_and_checking_defaults_to_all() {
    assert_eq!(
        choose(Some("alpha"), false, false).unwrap(),
        Games::Named("alpha")
    );
    assert_eq!(choose(None, true, false).unwrap(), Games::All);
    assert_eq!(choose(None, false, true).unwrap(), Games::All);
    assert_eq!(
        choose(Some("alpha"), false, true).unwrap(),
        Games::Named("alpha")
    );
    let err = choose(None, false, false).unwrap_err().to_string();
    assert!(err.contains("--all"), "{err}");
    assert!(choose(Some("alpha"), true, false).is_err());
}

#[test]
fn repacking_keeps_the_bytes_of_unchanged_pages_and_tables() {
    let root = temp_root("bytes");
    let dir = root.join("crates/alpha");
    make_game(&dir, [200, 10, 10, 255]);
    let packed = pack_game(&dir).unwrap();
    write_game(&dir, &packed).unwrap();
    let page_path = dir.join("packed/page-0.png");
    let other = reencoded(&packed.pages[0]);
    assert_ne!(
        other,
        std::fs::read(&page_path).unwrap(),
        "a different encoding"
    );
    std::fs::write(&page_path, &other).unwrap();
    let table = std::fs::read(dir.join("src/sprites.rs")).unwrap();

    write_game(&dir, &pack_game(&dir).unwrap()).unwrap();
    assert_eq!(
        std::fs::read(&page_path).unwrap(),
        other,
        "same pixels, kept"
    );
    assert_eq!(std::fs::read(dir.join("src/sprites.rs")).unwrap(), table);

    solid(&dir.join("art/hero.png"), 4, 3, [201, 10, 10, 255]);
    write_game(&dir, &pack_game(&dir).unwrap()).unwrap();
    assert_ne!(
        std::fs::read(&page_path).unwrap(),
        other,
        "new pixels, written"
    );
    std::fs::remove_dir_all(&root).unwrap();
}
