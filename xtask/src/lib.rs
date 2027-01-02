#![forbid(unsafe_code)]

pub mod docs;
pub mod docs_blocks;
pub mod docs_cache;
pub mod docs_commands;
pub mod docs_paths;
pub mod docs_reference;
pub mod docs_snapshot;
pub mod fonts;

pub use devtools::{
    android, android_gradle, app_store, aseprite, assets, audio, ios, ios_xcode, scan_private,
};

/// `cargo xtask web`: builds the browser versions of the engine's games into `dist/web/<game>/`. `cargo xtask web
/// <game>` builds one game with a module carrying only that game's code and assets. The build itself is
/// `devtools::web`.
pub mod web {
    use anyhow::Context;
    pub use devtools::web::*;
    use std::path::Path;

    /// The demo page, written next to the generated JavaScript and wasm.
    const PAGE: &str = include_str!("../assets/pong.html");
    const LANTERN_PAGE: &str = include_str!("../assets/lantern.html");
    const PLAYGROUND_PAGE: &str = include_str!("../assets/playground.html");
    const GARDEN_PAGE: &str = include_str!("../assets/garden.html");
    /// Teatime's page: the canvas, a Play button, the keys and a captions switch.
    const TEATIME_PAGE: &str = include_str!("../assets/teatime.html");
    /// Teatime's canvas and Play button alone, for the devlog to frame.
    const TEATIME_EMBED: &str = include_str!("../assets/teatime-embed.html");
    /// The script both Teatime pages share: it loads the module when Play is pressed and turns captions on.
    const TEATIME_SCRIPT: &str = include_str!("../assets/teatime.js");
    const VIDEO_DEMO_PAGE: &str = include_str!("../assets/video_demo.html");

    pub fn page() -> &'static str {
        PAGE
    }

    pub fn lantern_page() -> &'static str {
        LANTERN_PAGE
    }

    pub fn playground_page() -> &'static str {
        PLAYGROUND_PAGE
    }

    pub fn teatime_page() -> &'static str {
        TEATIME_PAGE
    }

    pub fn teatime_embed() -> &'static str {
        TEATIME_EMBED
    }

    pub fn teatime_script() -> &'static str {
        TEATIME_SCRIPT
    }

    /// A browser game: its name (the `web` crate's feature for it and its folder `dist/web/<name>/`) and the files its
    /// folder gets besides the module, by name.
    #[derive(Debug)]
    pub struct WebGame {
        pub name: &'static str,
        pub files: &'static [(&'static str, &'static str)],
    }

    /// Every browser game `cargo xtask web` builds.
    pub static GAMES: [WebGame; 6] = [
        WebGame {
            name: "pong",
            files: &[("index.html", PAGE)],
        },
        WebGame {
            name: "lantern",
            files: &[("index.html", LANTERN_PAGE)],
        },
        WebGame {
            name: "playground",
            files: &[("index.html", PLAYGROUND_PAGE)],
        },
        WebGame {
            name: "teatime",
            files: &[
                ("index.html", TEATIME_PAGE),
                ("embed.html", TEATIME_EMBED),
                ("play.js", TEATIME_SCRIPT),
            ],
        },
        WebGame {
            name: "garden",
            files: &[("index.html", GARDEN_PAGE)],
        },
        WebGame {
            name: "video_demo",
            files: &[("index.html", VIDEO_DEMO_PAGE)],
        },
    ];

    /// The browser game called `name`, or an error naming the choices.
    pub fn game(name: &str) -> anyhow::Result<&'static WebGame> {
        GAMES.iter().find(|g| g.name == name).with_context(|| {
            let names: Vec<&str> = GAMES.iter().map(|g| g.name).collect();
            format!(
                "no browser game {name:?}; choose one of {}",
                names.join(", ")
            )
        })
    }

    /// The `cargo` arguments that build the `web` crate's wasm module: with every game (its default features), or with
    /// only `game`'s code and assets.
    pub fn cargo_args(game: Option<&str>) -> Vec<String> {
        devtools::web::cargo_args("web", game.as_ref().map(std::slice::from_ref))
    }

    /// The `web` crate's features for a module with only `game`, whose shop is the pretend store with `test_store`.
    pub fn game_features(game: &str, test_store: bool) -> Vec<&str> {
        let store = test_store.then_some("test-store");
        [game].into_iter().chain(store).collect()
    }

    /// The crate holding the clips of the browser game `name`: its own, or `samples` for the video demo.
    pub fn video_crate(name: &str) -> &str {
        match name {
            "video_demo" => "samples",
            own => own,
        }
    }

    /// Copies the clips `name`'s manifest lists into `dir/videos/`, where its page fetches them; most games have
    /// none.
    pub fn write_videos(root: &Path, name: &str, dir: &Path) -> anyhow::Result<()> {
        devtools::assets::copy_videos(root, video_crate(name), &dir.join("videos"))?;
        Ok(())
    }

    /// `cargo xtask web <game>`: one game's folder, `dist/web/<game>/`, with a module carrying only that game, whose
    /// shop is the pretend store with `test_store`.
    pub fn build_game(root: &Path, name: &str, test_store: bool) -> anyhow::Result<()> {
        let game = game(name)?;
        let dir = root.join("dist/web").join(game.name);
        let web = WebBuild {
            package: "web",
            features: Some(&game_features(game.name, test_store)),
            pages: game.files,
            out: &dir,
        };
        devtools::web::build(root, &web)?;
        write_videos(root, game.name, &dir)
    }

    /// `cargo xtask web`: every game's folder, all sharing one module that carries every game (quicker to build than one
    /// module per game, but each page downloads every game).
    pub fn build(root: &Path) -> anyhow::Result<()> {
        let out_dir = root.join("dist/web/pong");
        let web = WebBuild {
            package: "web",
            features: None,
            pages: GAMES[0].files,
            out: &out_dir,
        };
        devtools::web::build(root, &web)?;
        let [_, js, wasm] = OUTPUT_FILES;
        for game in GAMES.iter().filter(|g| !g.files.is_empty()) {
            let dir = root.join("dist/web").join(game.name);
            if dir != out_dir {
                std::fs::create_dir_all(&dir)?;
                for file in [js, wasm] {
                    std::fs::copy(out_dir.join(file), dir.join(file))?;
                }
            }
            write_pages(game.files, &dir)?;
            write_videos(root, game.name, &dir)?;
            println!("wrote {}", dir.display());
        }
        Ok(())
    }
}

/// The platforms `cargo xtask release` builds for. A game's own `xtask` makes its own list and adds any others.
pub fn platform_builders() -> builders::Builders {
    builders::Builders::new()
        .with(build_web::Web)
        .with(build_apple::Ios::default())
        .with(build_apple::Mac::default())
        .with(build_android::Android)
        .with(build_linux::Linux::default())
        .with(build_windows::Windows::default())
        .with_by_name(build_playdate::Playdate::default())
        .with_by_name(build_intellivision::Intellivision::default())
}

pub mod bundle;
pub mod check_determinism;
pub mod clip;
pub mod downstream;
pub mod gate;
pub mod import_map;
pub mod new_game;
pub mod repro;

pub use gate::assertions::assertion_lines;
pub use gate::checks::protected::protected_violations;
pub use gate::checks::size::changed_source_lines;
pub use gate::report::{Report, Status, Tier};
