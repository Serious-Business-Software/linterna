#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use xtask::Tier;
use xtask::bundle::Target;
use xtask::gate::{self, GateArgs};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum DocsCommand {
    /// Check the docs in docs/site against a release tag, then write them into the website repository.
    Snapshot {
        #[arg(long)]
        tag: String,
        /// The website repository (it must hold hugo.toml).
        #[arg(long)]
        site: PathBuf,
    },
    /// Regenerate the command line and MCP tool pages in docs/site/agent/ from the program at --tag.
    Reference {
        #[arg(long)]
        site: Option<PathBuf>,
        #[arg(long)]
        root: Option<PathBuf>,
        #[arg(long, default_value = "HEAD")]
        tag: String,
    },
    /// Check the docs pages in docs/site/: front matter, links, anchors, style. Exits non-zero on any problem.
    Check {
        /// The pages folder (default docs/site).
        #[arg(long)]
        site: Option<PathBuf>,
        /// The repository whose code the pages describe (default this one).
        #[arg(long)]
        root: Option<PathBuf>,
        /// The revision to check them against, in a scratch worktree (default HEAD); a tag for a release.
        #[arg(long, default_value = "HEAD")]
        tag: String,
        /// Only the page checks (front matter, links, style): no builds, no code blocks. For writing pages.
        #[arg(long)]
        quick: bool,
    },
}

#[derive(Subcommand)]
enum Command {
    /// Check, generate and snapshot the documentation pages.
    Docs {
        #[command(subcommand)]
        command: DocsCommand,
    },
    /// Check game crates or Rust files for floats and HashMap/HashSet outside comments and literals.
    CheckDeterminism {
        /// One or more Rust source files or crate directories to scan.
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Run the merge gate.
    Gate(Box<GateArgs>),
    /// Build the browser games into dist/web/<game>/, sharing one module with every game, or only `game`, with a
    /// module carrying only that game's code and assets (pong, lantern, playground, teatime, garden).
    Web {
        game: Option<String>,
        /// Sell through the pretend store, which takes no money, to try the game's shop. Never publish such a build.
        #[arg(long, requires = "game")]
        test_store: bool,
    },
    /// Package one game for macOS (pong, lantern, particles) or the web (pong, lantern, playground, teatime,
    /// garden).
    Bundle {
        game: String,
        #[arg(long, value_enum)]
        target: Target,
    },
    /// Package a game crate as an iOS app in dist/ios/, optionally installing and launching it on a simulator.
    Ios {
        /// The game's package, which must have a binary of the same name.
        package: String,
        #[arg(long, value_enum, default_value = "simulator")]
        target: xtask::ios::IosTarget,
        #[arg(long)]
        release: bool,
        /// Install and launch on this booted simulator (its UDID from `xcrun simctl list devices booted`).
        #[arg(long)]
        run: Option<String>,
        /// Instead, write the Xcode project for running on a device into ios/<Name>/ (or --out) and run xcodegen.
        #[arg(long, conflicts_with_all = ["run", "release", "target"])]
        xcode: bool,
        /// Instead, add one to `ios_build` in the game's manifest and regenerate its Xcode project (or --out).
        #[arg(long, conflicts_with_all = ["run", "release", "target", "xcode"])]
        bump_build: bool,
        /// With --xcode or --bump-build, the folder for the project, inside the repository.
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
    /// Package a game crate as an Android APK or Google Play AAB in dist/android/, optionally running via adb.
    Android {
        /// The game's package, which must export `pub fn play() -> anyhow::Result<()>`.
        package: String,
        /// Build in release mode (R8 minified; signs when signing.properties is present).
        #[arg(long)]
        release: bool,
        /// Build a Google Play App Bundle (.aab) instead of an APK.
        #[arg(long)]
        aab: bool,
        /// Target Android ABI (defaults to arm64-v8a for release or connected device ABI for --run).
        #[arg(long, value_enum)]
        abi: Option<xtask::android::AndroidAbi>,
        /// Install and launch the built APK on a connected Android device or emulator (optionally specify adb serial).
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        run: Option<String>,
        /// Instead, generate/update the Gradle project under android/<Name>/ (or --out).
        #[arg(long, conflicts_with_all = ["release", "aab", "abi", "run"])]
        gradle: bool,
        /// Instead, add one to `android_version_code` in the game's manifest and regenerate its Gradle project (or --out).
        #[arg(long, conflicts_with_all = ["release", "aab", "abi", "run", "gradle"])]
        bump_build: bool,
        /// With --gradle or --bump-build (or a custom project path), the Gradle project folder.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Build one game for every platform at one version, into dist/release/<Name>/<version>-<build>/. It uploads nothing.
    Release {
        #[command(flatten)]
        args: builders::ReleaseArgs,
        /// The game's own repository, for a game made with `new --path` (default this one).
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Run every game repository's tests (xtask/downstream.txt) against this checkout, or only `game`'s.
    Downstream { game: Option<String> },
    /// List what is left to make in App Store Connect and Play Console for a game's leaderboards and achievements, and
    /// check the ids in its manifest. It creates nothing in any account.
    Social {
        /// The game's package, which must have a binary of the same name that plays with `linterna::Play::run`.
        package: String,
        /// The game's own repository, for a game made with `new --path` (default this one).
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Write a game's `.storekit` file from its products, for trying purchases in Xcode, and list what is left to
    /// enter in App Store Connect and Play Console. It creates nothing in any account.
    Store {
        /// The game's package, which must have a binary of the same name that plays with `linterna::Play::run`.
        package: String,
        /// The game's own repository, for a game made with `new --path` (default this one).
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Write a game's screenshots headlessly, with no window or simulator.
    Screenshots {
        /// The game's package, which must have a binary of the same name that plays with `linterna::Play::run`.
        package: String,
        /// At every display size App Store Connect needs, for each of the game's `Game::store_scenes`.
        #[arg(
            long,
            conflicts_with = "play_store",
            required_unless_present = "play_store"
        )]
        app_store: bool,
        /// At every display size Google Play Console needs, for each of the game's `Game::store_scenes`.
        #[arg(
            long,
            conflicts_with = "app_store",
            required_unless_present = "app_store"
        )]
        play_store: bool,
        /// The folder for them (default dist/app-store/<Name>/ or dist/play-store/<Name>/).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Draw a replay's tick range headlessly into an animated GIF (or PNGs with --png), with no window.
    Clip {
        /// The game's package, which must have a binary of the same name that plays with `linterna::Play::run`.
        package: String,
        /// The replay file (JSON, as `Session::record` or a bug report writes it).
        replay: PathBuf,
        /// The first tick drawn.
        #[arg(long, default_value_t = 0)]
        from: u32,
        /// The last tick drawn.
        #[arg(long)]
        to: u32,
        /// Draw every Nth tick.
        #[arg(long, default_value_t = 2)]
        every: u32,
        /// Frame size in pixels.
        #[arg(long, default_value = "640x360")]
        size: String,
        /// Where to write (default dist/clips/<replay>.gif, or a folder of that name with --png).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Write tick-NNNNNN.png files into a folder instead of a GIF.
        #[arg(long)]
        png: bool,
    },
    /// Turn a bug report into a regression test in the package's tests/ folder: check that the report (an F9
    /// report folder or its bundle.json) reproduces bit for bit, then write `tests/bug_<game>_t<tick>.rs` and its
    /// bundle, pinning the report's hash and asking for the expected behavior, or asserting `--expect`.
    Repro {
        /// The report folder or its bundle.json, relative to the repository root unless absolute.
        bundle: PathBuf,
        /// The game's package.
        #[arg(long, short)]
        package: String,
        /// The package's binary that plays the game with `linterna::Play::run` (default: the one named like the
        /// game, else like the package).
        #[arg(long)]
        bin: Option<String>,
        /// A replay query that should hold at the report tick, such as "/alive == true"; the test asserts it, so it
        /// fails until the bug is fixed.
        #[arg(long)]
        expect: Option<String>,
    },
    /// Pack every font in assets/fonts/fonts.json into its glyph atlas and metrics table.
    Fonts {
        /// Write nothing; fail if any committed output differs from a fresh pack.
        #[arg(long)]
        check: bool,
    },
    /// Pack one game's images (`crates/<game>/assets.json`) into `packed/` pages and a `src/sprites.rs` table.
    Assets {
        /// The game: its folder name under `crates/`, or the path of a crate folder with an `assets.json`.
        game: Option<String>,
        /// Repack every game in the workspace instead of one.
        #[arg(long)]
        all: bool,
        /// Only report packed files that do not match their inputs (every game unless one is named); fail if any.
        #[arg(long)]
        check: bool,
        /// L3D2 texture/cook profile for 3D models.
        #[arg(long, value_enum, default_value = "portable")]
        model_profile: xtask::assets::ModelProfile,
    },
    /// Encode every game's WAV sources (`crates/<game>/audio/source/*.wav`) to Ogg Vorbis in `audio/`.
    Audio {
        /// Write nothing; fail if any Ogg file does not match its source.
        #[arg(long)]
        check: bool,
    },
    /// Bake a GeoJSON or Overpass file into base layers: shapes.base.json, tiles.base.json, points.json, report.txt.
    ImportMap(Box<xtask::import_map::ImportMapArgs>),
    /// Start a new game from the starter: `crates/<name>`, or a standalone crate at `--path`.
    New {
        name: String,
        /// Put it here, outside this repository, as a crate of its own.
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Check every blob, message, author and committer in the history for private information; fail on any hit.
    ScanPrivate {
        /// The repository to scan (default this one).
        #[arg(long)]
        repo: Option<PathBuf>,
        /// The private patterns file, one literal string per line (default the file `$PRIVATE_PATTERNS` names).
        #[arg(long)]
        patterns: Option<PathBuf>,
    },
    /// Install a pre-push hook that runs `cargo xtask scan-private`.
    Hooks,
    /// Run the determinism comparisons for one scenario file (used by the gate).
    #[command(hide = true)]
    Determinism {
        #[arg(long)]
        scenario: PathBuf,
        /// `step` or `full`.
        #[arg(long, default_value = "step")]
        tier: String,
        /// Run every multi-threaded pass on a pool of exactly this many threads.
        #[arg(long)]
        threads: Option<usize>,
    },
    /// Print the candidate's cross-platform scenario hashes as one JSON line (used by the remote gate).
    #[command(hide = true)]
    XpHashes {
        #[arg(long, default_value = "HEAD")]
        candidate: String,
        #[arg(long)]
        full: bool,
    },
}

fn main() -> anyhow::Result<ExitCode> {
    let ok = match Cli::parse().command {
        Command::CheckDeterminism { paths } => {
            let findings = xtask::check_determinism::scan_paths(&paths)?;
            for finding in &findings {
                eprintln!("{finding}");
            }
            findings.is_empty()
        }
        Command::Gate(args) => gate::run(&args)?,
        Command::Docs { command } => {
            let here = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            match command {
                DocsCommand::Snapshot { tag, site } => {
                    xtask::docs_snapshot::run_snapshot(here, &tag, &site)?;
                    true
                }
                DocsCommand::Reference { site, root, tag } => {
                    let site = site.unwrap_or_else(|| here.join("docs/site"));
                    xtask::docs::run_reference(
                        &site,
                        &root.unwrap_or_else(|| here.to_path_buf()),
                        &tag,
                    )?;
                    true
                }
                DocsCommand::Check {
                    site,
                    root,
                    tag,
                    quick,
                } => {
                    let site = site.unwrap_or_else(|| here.join("docs/site"));
                    let root = root.unwrap_or_else(|| here.to_path_buf());
                    xtask::docs::run_check(&site, &root, &tag, quick)?
                }
            }
        }
        Command::Web { game, test_store } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            match game {
                Some(game) => xtask::web::build_game(root, &game, test_store)?,
                None => xtask::web::build(root)?,
            }
            true
        }
        Command::ScanPrivate { repo, patterns } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            let repo = repo.unwrap_or_else(|| root.to_path_buf());
            xtask::scan_private::run_scan(&repo, patterns.as_deref())?
        }
        Command::Hooks => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            let hook = xtask::scan_private::install_hook(root)?;
            println!("installed {}", hook.display());
            true
        }
        Command::Bundle { game, target } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            xtask::bundle::build_named(root, &game, target)?;
            true
        }
        Command::Ios {
            package,
            target,
            release,
            run,
            xcode,
            bump_build,
            out,
        } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            if out.is_some() && !xcode && !bump_build {
                anyhow::bail!("--out needs --xcode or --bump-build");
            }
            if bump_build {
                let build = xtask::ios::bump_build(root, &package)?;
                println!("{package} is now build {build}");
                xtask::ios_xcode::generate(root, &package, out.as_deref())?;
            } else if xcode {
                xtask::ios_xcode::generate(root, &package, out.as_deref())?;
            } else {
                xtask::ios::build(root, &package, target, release, run.as_deref())?;
            }
            true
        }
        Command::Android {
            package,
            release,
            aab,
            abi,
            run,
            gradle,
            bump_build,
            out,
        } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            if bump_build {
                let code = xtask::android::bump_version_code(root, &package)?;
                println!("{package} is now Android versionCode {code}");
                xtask::android_gradle::generate(root, &package, out.as_deref())?;
            } else if gradle {
                xtask::android_gradle::generate(root, &package, out.as_deref())?;
            } else {
                let run_opt = run
                    .as_deref()
                    .map(|serial| (!serial.is_empty()).then_some(serial));
                let opts = xtask::android::BuildOptions {
                    release,
                    aab,
                    abi,
                    run: run_opt,
                    out: out.as_deref(),
                };
                xtask::android::build(root, &package, &opts)?;
            }
            true
        }
        Command::Release { args, path } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            let root = path.map_or_else(|| Ok(root.to_path_buf()), std::fs::canonicalize)?;
            xtask::platform_builders().release(&root, &args)?;
            true
        }
        Command::Downstream { game } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            xtask::downstream::downstream(root, game.as_deref())?;
            true
        }
        Command::Store { package, path } => {
            let here = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            let root = path.unwrap_or_else(|| here.to_path_buf());
            devtools::storekit::run(&root, &package)?;
            true
        }
        Command::Social { package, path } => {
            let here = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            let root = path.unwrap_or_else(|| here.to_path_buf());
            print!("{}", devtools::social_setup::run(&root, &package)?);
            true
        }
        Command::Screenshots {
            package,
            play_store,
            out,
            ..
        } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            if play_store {
                xtask::app_store::play_store_screenshots(root, &package, out.as_deref())?;
            } else {
                xtask::app_store::screenshots(root, &package, out.as_deref())?;
            }
            true
        }
        Command::Clip {
            package,
            replay,
            from,
            to,
            every,
            size,
            out,
            png,
        } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            let spec = xtask::clip::Spec {
                from,
                to,
                every,
                size: xtask::clip::parse_size(&size)?,
            };
            let request = xtask::clip::request(root, &replay, spec, out.as_deref(), png);
            xtask::clip::clip(root, &package, &request)?;
            true
        }
        Command::Repro {
            bundle,
            package,
            bin,
            expect,
        } => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            xtask::repro::repro(root, &bundle, &package, bin.as_deref(), expect.as_deref())?;
            true
        }
        Command::Fonts { check } => {
            let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            if check {
                let stale = xtask::fonts::stale(repo)?;
                for path in &stale {
                    eprintln!("stale: {} (run `cargo xtask fonts`)", path.display());
                }
                stale.is_empty()
            } else {
                for path in xtask::fonts::write_all(repo)? {
                    println!("wrote {}", path.display());
                }
                true
            }
        }
        Command::Assets {
            game,
            all,
            check,
            model_profile,
        } => xtask::assets::run_with_profile(
            Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap(),
            xtask::assets::choose(game.as_deref(), all, check)?,
            check,
            model_profile,
        )?,
        Command::Audio { check } => xtask::audio::run(
            Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap(),
            check,
        )?,
        Command::ImportMap(args) => {
            xtask::import_map::run(&args)?;
            true
        }
        Command::New { name, path } => {
            let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
            let dest = xtask::new_game::create(repo, &name, path.as_deref())?;
            println!(
                "made {}; play it with `cargo run` there (or `cargo run -p {name}` in this repository)",
                dest.display()
            );
            true
        }
        Command::Determinism {
            scenario,
            tier,
            threads,
        } => {
            let tier = if tier == "full" {
                Tier::Full
            } else {
                Tier::Step
            };
            xtask::gate::checks::determinism::run_one_on(&scenario, tier, threads)
        }
        Command::XpHashes { candidate, full } => {
            let tier = if full { Tier::Full } else { Tier::Step };
            let work =
                std::env::current_dir()?.join(format!("target/gate/xp-{}", std::process::id()));
            let line = match xtask::gate::remote::xp_hashes(Path::new("."), &candidate, tier, &work)
            {
                Ok(hashes) => serde_json::json!({ "hashes": hashes }),
                Err(e) => serde_json::json!({ "error": e }),
            };
            println!("{line}");
            line.get("hashes").is_some()
        }
    };
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
