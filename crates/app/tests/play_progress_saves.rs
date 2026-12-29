use app::Catalog;
use app::cli::Tool;
use clap::Parser;
use game::launch::LaunchContext;
use game::save::{SaveGame, Saves};
use game::session::Session;
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use runtime::saves::SaveFolder;
use std::path::{Path, PathBuf};
use std::process::Command;

fn cli_without_data_folder() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_linterna"));
    for key in ["HOME", "APPDATA", "XDG_DATA_HOME"] {
        cmd.env_remove(key);
    }
    cmd
}

#[test]
fn live_cli_play_for_dig_reports_a_missing_progress_folder() {
    let output = cli_without_data_folder()
        .args(["play", "dig", "--mute", "--exit-after-frames", "1"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        stderr.contains("no platform data folder for dig's progress saves"),
        "{stderr}"
    );
}

#[test]
fn the_builtin_save_sample_runs_headlessly_and_is_listed_as_a_preview() {
    let output = cli_without_data_folder()
        .args(["game-run", "dig", "--ticks", "2"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let summary: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(summary["game"], "dig");
    assert_eq!(summary["tick"], 2);

    let catalog = Catalog::builtin();
    let lists_dig = |previews| {
        catalog
            .agent_registry(previews)
            .entries
            .iter()
            .any(|game| game.name == "dig")
    };
    assert!(!lists_dig(false));
    assert!(lists_dig(true));
}

struct LaunchProbe;

impl Game for LaunchProbe {
    type Config = ();
    type State = ();
    const NAME: &'static str = "cli-progress-launch-probe";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }

    fn init_launched(_: &(), _: u32, launch: &LaunchContext) -> Result<(), ConfigError> {
        let message = match launch.saved(0) {
            Some(slot) if slot.tick == 1 => "checkpoint available at launch",
            _ => "checkpoint missing at launch",
        };
        // Return before the window opens so the CLI path can be tested on headless workers.
        Err(ConfigError::Invalid {
            field: "launch".into(),
            problem: message.into(),
        })
    }

    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}

    fn hash(_: &(), _: &mut StateHasher) {}

    fn draw(_: &(), _: &mut DrawList) {}

    fn view(_: &()) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

impl SaveGame for LaunchProbe {
    const SLOTS: &'static [&'static str] = &["checkpoint"];
}

fn check_custom_launch(root: &Path) {
    let folder = SaveFolder::on_device(LaunchProbe::NAME).unwrap();
    assert!(folder.dir().starts_with(root));
    let mut saves = Saves::<LaunchProbe, _>::new(folder);
    let mut session = Session::<LaunchProbe>::from_json(serde_json::Value::Null, 1, 60).unwrap();
    session.step(&Inputs::default());
    saves.save("checkpoint", &session, 0).unwrap();

    let catalog = Catalog::new().game_with_saves::<LaunchProbe>("null", "CLI launch saves test");
    assert_eq!(catalog.names(), [LaunchProbe::NAME]);
    assert_eq!(catalog.default_config(LaunchProbe::NAME), Some("null"));

    let base = [
        "linterna",
        "play",
        LaunchProbe::NAME,
        "--mute",
        "--exit-after-frames",
        "1",
    ];
    let ordinary = Tool::parse_from(base);
    let recording = Tool::parse_from(base.into_iter().chain(["--record", "recorded.json"]));
    for (tool, expected) in [
        (ordinary, "checkpoint available at launch"),
        (recording, "checkpoint missing at launch"),
    ] {
        let error = app::tool::run_tool(&catalog, tool).unwrap_err();
        assert!(format!("{error:#}").contains(expected), "{error:#}");
    }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn custom_catalog_live_play_lists_progress_saves_at_launch() {
    const CHILD: &str = "LINTERNA_CLI_SAVE_PROBE_ROOT";
    if let Some(root) = std::env::var_os(CHILD) {
        check_custom_launch(Path::new(&root));
        return;
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "linterna-cli-save-probe-{}-{now}",
        std::process::id()
    ));
    std::fs::create_dir(&path).unwrap();
    let root = Scratch(path);
    let thread = std::thread::current();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", thread.name().unwrap()])
        .current_dir(&root.0)
        .env(CHILD, &root.0)
        .env("HOME", &root.0)
        .env("APPDATA", &root.0)
        .env("XDG_DATA_HOME", &root.0)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}{stderr}"
    );
}
