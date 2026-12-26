//! A game for a handheld gets its black and white atlas pages as two bits a pixel; its other pages, and every other
//! game's, stay PNGs.

use std::path::{Path, PathBuf};
use xtask::assets::{Rgba, check_game, pack_game, png_bytes, write_game};

/// Writes a game with one image of these pixels, 4 by 4, and packs it.
fn pack(dir: &Path, needs: &str, colors: [[u8; 4]; 2]) {
    let px = colors.concat().repeat(8);
    let (w, h) = (4, 4);
    std::fs::write(dir.join("fish.png"), png_bytes(&Rgba { w, h, px }).unwrap()).unwrap();
    let manifest = r#"{"images": {"fish": "fish.png"}}"#;
    std::fs::write(dir.join("assets.json"), manifest).unwrap();
    let cargo = format!("[package]\nname = \"my-game\"\n\n[dependencies]\n{needs} = \"1\"\n");
    std::fs::write(dir.join("Cargo.toml"), cargo).unwrap();
    write_game(dir, &pack_game(dir).unwrap()).unwrap();
}

/// The files in `packed`, and the ones that the table names.
fn pages(dir: &Path) -> (Vec<String>, String) {
    let files = std::fs::read_dir(dir.join("packed")).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    let table = std::fs::read_to_string(dir.join("src/sprites.rs")).unwrap();
    (names.collect(), table)
}

fn folder(name: &str) -> PathBuf {
    let id = std::process::id();
    let dir = std::env::temp_dir().join(format!("xtask-one-bit-pages-{name}-{id}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    dir
}

#[test]
fn a_page_changes_its_form_with_its_pixels() {
    let dir = folder("form");
    let (plain, grey) = ([[0, 0, 0, 255], [255; 4]], [[9, 9, 9, 255], [255; 4]]);
    for (needs, colors, name) in [
        ("handheld", plain, "page-0.bits"),
        ("handheld", grey, "page-0.png"),
        ("handheld", plain, "page-0.bits"),
        ("linterna", plain, "page-0.png"),
    ] {
        pack(&dir, needs, colors);
        let (files, table) = pages(&dir);
        assert_eq!(files, [name], "the other form is gone");
        assert!(table.contains(&format!("include_bytes!(\"../packed/{name}\")")));
        assert!(check_game(&dir).unwrap().is_empty());
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_page_of_bits_is_checked() {
    let dir = folder("check");
    pack(&dir, "handheld", [[0, 0, 0, 255], [255; 4]]);
    let path = dir.join("packed/page-0.bits");
    let mut bytes = std::fs::read(&path).unwrap();
    assert_eq!(
        bytes.len(),
        16 + 8 * 8,
        "8 by 8 pixels with the space around the fish"
    );
    assert!(bytes.starts_with(b"\x891BIT"));
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::write(&path, bytes).unwrap();
    std::fs::write(dir.join("packed/page-0.png"), "left from before").unwrap();
    let stale = check_game(&dir).unwrap();
    assert_eq!(stale.len(), 2, "{stale:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}
