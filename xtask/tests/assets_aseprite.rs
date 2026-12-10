//! `assets.json` lists Aseprite files directly: their frames are packed and their tags become clips (lane Q-2).

use xtask::aseprite::{flatten, parse};
use xtask::assets::{check_game, pack_game, write_game};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/tests/data/aseprite/{name}.aseprite.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let hex: Vec<u8> = std::fs::read(path)
        .unwrap()
        .into_iter()
        .filter(u8::is_ascii_hexdigit)
        .collect();
    hex.chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

fn game(tag: &str, manifest: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "linterna-assets-aseprite-{tag}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("hero.aseprite"), fixture("rgba")).unwrap();
    std::fs::write(root.join("dust.ase"), fixture("gray")).unwrap();
    std::fs::write(root.join("assets.json"), manifest).unwrap();
    root
}

#[test]
fn aseprite_frames_are_packed_as_flattened() {
    let root = game(
        "pack",
        r#"{"images": {"hero": "hero.aseprite", "dust": "dust.ase"}}"#,
    );
    let packed = pack_game(&root).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    let hero = packed.sprites.iter().find(|s| s.0 == "hero").unwrap();
    assert_eq!(hero.2, 3);
    let flat = flatten(&parse(&fixture("rgba")).unwrap()).unwrap();
    for (i, frame) in flat.iter().enumerate() {
        let [page, x, y, w, h] = packed.rects[hero.1 as usize + i];
        assert_eq!([w, h], [4, 3]);
        let page = &packed.pages[page as usize];
        for row in 0..h {
            let at = (((y + row) * page.w + x) * 4) as usize;
            let want = &frame.px[(row * w * 4) as usize..((row + 1) * w * 4) as usize];
            assert_eq!(
                &page.px[at..at + (w * 4) as usize],
                want,
                "frame {i} row {row}"
            );
        }
    }
    let dust = packed.sprites.iter().find(|s| s.0 == "dust").unwrap();
    assert_eq!(dust.2, 1);
}

#[test]
fn tags_become_clips_in_milliseconds_and_untagged_files_get_one_clip() {
    let root = game(
        "clips",
        r#"{"images": {"hero": "hero.aseprite", "dust": "dust.ase"}}"#,
    );
    write_game(&root, &pack_game(&root).unwrap()).unwrap();
    assert!(check_game(&root).unwrap().is_empty());
    let table = std::fs::read_to_string(root.join("src/sprites.rs")).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    for snippet in [
        "pub fn clip_hero_walk(tick_rate: u32) -> game::Clip",
        "game::Clip::from_millis(HERO, &[(0, 100), (1, 150)], tick_rate.max(1), game::Playback::Loop)",
        "pub fn clip_hero_rewind(tick_rate: u32)",
        "from_millis(HERO, &[(2, 80), (1, 150), (0, 100)], tick_rate.max(1), game::Playback::Loop)",
        "from_millis(HERO, &[(0, 100), (1, 150), (2, 80)], tick_rate.max(1), game::Playback::PingPong)",
        "pub fn clip_hero_bounce_back(tick_rate: u32)",
        "from_millis(HERO, &[(2, 80), (1, 150)], tick_rate.max(1), game::Playback::PingPong)",
        "pub fn clip_hero_hit_back(tick_rate: u32)",
        "from_millis(HERO, &[(2, 80), (1, 150)], tick_rate.max(1), game::Playback::Once)",
        "pub fn clip_dust(tick_rate: u32)",
        "from_millis(DUST, &[(0, 100)], tick_rate.max(1), game::Playback::Loop)",
    ] {
        assert!(table.contains(snippet), "missing {snippet} in {table}");
    }
}

#[test]
fn aseprite_images_refuse_frame_sizes_and_clashing_clip_names() {
    let strip = game(
        "strip",
        r#"{"images": {"hero": {"path": "hero.aseprite", "frame": [2, 3]}}}"#,
    );
    let err = format!("{:#}", pack_game(&strip).unwrap_err());
    std::fs::remove_dir_all(&strip).unwrap();
    assert!(err.contains("has its own frames"), "{err}");
    let clash = game(
        "clash",
        r#"{"images": {"hero": "hero.aseprite"},
            "clips": {"hero_walk": {"frames": ["hero"], "ticks_per_frame": 1, "playback": "loop"}}}"#,
    );
    let err = format!("{:#}", pack_game(&clash).unwrap_err());
    std::fs::remove_dir_all(&clash).unwrap();
    assert!(err.contains("clip hero_walk is both"), "{err}");
    // An untagged file named `hero_walk` makes the same clip as hero's `walk` tag.
    let twice = game(
        "twice",
        r#"{"images": {"hero": "hero.aseprite", "hero_walk": "dust.ase"}}"#,
    );
    let err = format!("{:#}", pack_game(&twice).unwrap_err());
    std::fs::remove_dir_all(&twice).unwrap();
    assert!(err.contains("both make the clip hero_walk"), "{err}");
    let broken = game("broken", r#"{"images": {"hero": "hero.aseprite"}}"#);
    std::fs::write(broken.join("hero.aseprite"), &fixture("rgba")[..300]).unwrap();
    let err = format!("{:#}", pack_game(&broken).unwrap_err());
    std::fs::remove_dir_all(&broken).unwrap();
    assert!(
        err.contains("hero.aseprite") && err.contains("truncated"),
        "{err}"
    );
}

#[test]
fn an_image_picks_its_aseprite_layers_by_name() {
    let root = game(
        "layers",
        r#"{"images": {
            "hero": {"path": "hero.aseprite", "layers": ["hidden"]},
            "dust": {"path": "dust.ase", "hide_layers": []}
        }}"#,
    );
    let refused = pack_game(&root).unwrap_err();
    std::fs::write(
        root.join("assets.json"),
        r#"{"images": {"hero": {"path": "hero.aseprite", "layers": ["hidden"]}}}"#,
    )
    .unwrap();
    let packed = pack_game(&root).unwrap();
    std::fs::write(
        root.join("assets.json"),
        r#"{"images": {"hero": {"path": "hero.aseprite", "hide_layers": ["guide"]}}}"#,
    )
    .unwrap();
    let missing = pack_game(&root).unwrap_err();
    std::fs::remove_dir_all(&root).unwrap();
    assert!(
        format!("{refused:#}").contains("name one of layers and hide_layers"),
        "{refused:#}"
    );
    assert!(
        format!("{missing:#}").contains("no layer \"guide\""),
        "{missing:#}"
    );
    let hero = packed.sprites.iter().find(|s| s.0 == "hero").unwrap();
    let [page, x, y, w, h] = packed.rects[hero.1 as usize];
    let page = &packed.pages[page as usize];
    for row in 0..h {
        for col in 0..w {
            let at = (((y + row) * page.w + x + col) * 4) as usize;
            assert_eq!(page.px[at..at + 4], [9, 9, 9, 255], "only the hidden layer");
        }
    }
}
