//! The web project of a game that has no web crate of its own: a wrapper crate beside the game that registers it with
//! the web player, taking the engine from wherever the game does, and a page that is the game's to edit.

use build_web::wrapper::{engine_dependency, write};
use builders::{GameInfo, conformance};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn game(settings: &str) -> GameInfo {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir: PathBuf =
        std::env::temp_dir().join(format!("build-web-wrapper-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    std::fs::write(game.dir.join("coin_rush.json"), "{}").unwrap();
    let manifest = game.dir.join("Cargo.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text += "\n[features]\nwindow = []\n\n[package.metadata.linterna]\n";
    text += settings;
    text += "\n[dependencies]\nlinterna = { path = \"../linterna\" }\n";
    std::fs::write(&manifest, text).unwrap();
    GameInfo::load(&dir, "coin_rush").unwrap()
}

fn prepare(game: &GameInfo) -> anyhow::Result<()> {
    let dir = game.root.join("web/CoinRush");
    write(game, &dir.join("rust"), &dir.join("page"))
}

fn read(game: &GameInfo, file: &str) -> String {
    let path = game.root.join("web/CoinRush").join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"))
}

#[test]
fn the_wrapper_registers_the_game_and_reaches_both_crates_by_relative_path() {
    let game = game("");
    prepare(&game).unwrap();
    let manifest = read(&game, "rust/Cargo.toml");
    for line in [
        "name = \"coin_rush_web\"",
        "coin_rush = { path = \"../../../crates/coin_rush\", default-features = false }",
        "web = { path = \"../../../crates/web\", default-features = false }",
        "[workspace]",
    ] {
        assert!(manifest.lines().any(|l| l == line), "{line}\n{manifest}");
    }
    let lib = read(&game, "rust/src/lib.rs");
    assert!(lib.contains("GameEntry::new::<coin_rush::CoinRush>(\"coin_rush\", CONFIG)"));
    assert!(lib.contains("include_str!(\"../../../../crates/coin_rush/coin_rush.json\")"));
    let page = read(&game, "page/index.html");
    assert!(page.contains("<title>Coin Rush</title>"));
    assert!(page.contains("start(\"game\", \"coin_rush\","));
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn the_manifest_names_another_game_type_and_player() {
    let game = game(
        "web_game = \"game::Rush\"\nweb_player = \"saves\"\nweb_sounds = \"sounds::sounds\"\n",
    );
    prepare(&game).unwrap();
    let lib = read(&game, "rust/src/lib.rs");
    assert!(
        lib.contains("GameEntry::with_saves::<coin_rush::game::Rush>("),
        "{lib}"
    );
    assert!(
        lib.contains(".sounds(|backend| coin_rush::sounds::sounds().player(backend))"),
        "{lib}"
    );
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn a_setting_that_is_not_one_is_refused() {
    for bad in [
        "web_player = \"loud\"\n",
        "web_player = 3\n",
        "web_game = \"Rush>(); evil::<X\"\n",
    ] {
        let game = game(bad);
        let e = prepare(&game);
        assert!(e.unwrap_err().to_string().contains("web_"), "{bad}");
        let _ = std::fs::remove_dir_all(&game.root);
    }
}

#[test]
fn the_page_belongs_to_the_game_once_it_is_written() {
    let game = game("");
    prepare(&game).unwrap();
    let page = game.root.join("web/CoinRush/page/index.html");
    std::fs::write(&page, "my own page").unwrap();
    prepare(&game).unwrap();
    assert_eq!(read(&game, "page/index.html"), "my own page");
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn an_engine_taken_from_git_is_taken_from_the_same_place() {
    fn from(source: &str) -> anyhow::Result<String> {
        engine_dependency("web", Some(source), Path::new("/unused"))
    }
    let url = "git+ssh://git@example.com/studio/linterna.git";
    assert_eq!(
        from(&format!("{url}?rev=0d2e218#0d2e218c66c6")).unwrap(),
        "web = { git = \"ssh://git@example.com/studio/linterna.git\", rev = \"0d2e218\", default-features = false }"
    );
    assert_eq!(
        from(&format!("{url}?branch=develop#0d2e218c66c6")).unwrap(),
        "web = { git = \"ssh://git@example.com/studio/linterna.git\", branch = \"develop\", default-features = false }"
    );
    assert_eq!(
        from(&format!("{url}#0d2e218c66c6")).unwrap(),
        "web = { git = \"ssh://git@example.com/studio/linterna.git\", default-features = false }"
    );
    assert!(from("registry+https://github.com/rust-lang/crates.io-index").is_err());
}
