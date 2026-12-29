//! Command line arguments.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::{Path, PathBuf};

/// Selects the game for an executable installed under an app bundle's `Contents/MacOS`.
pub fn bundled_game(executable: &Path) -> Option<&str> {
    bundled_game_in(executable, crate::registry::games())
}

/// [`bundled_game`] for an executable that may be named after any of `games`.
pub fn bundled_game_in<'a>(executable: &'a Path, games: &[&str]) -> Option<&'a str> {
    let macos = executable.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let game = executable.file_name()?.to_str()?;
    (macos.ends_with("MacOS")
        && contents.ends_with("Contents")
        && bundle.extension().is_some_and(|ext| ext == "app")
        && games.contains(&game))
    .then_some(game)
}

#[derive(Parser)]
#[command(name = "linterna", about = "Linterna, a game engine for AI agents")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

/// The `run` command alone; `Tool` is the full command line.
#[derive(Subcommand)]
pub enum Command {
    /// Open a window and run a scenario.
    Run(RunArgs),
}

/// The full command line of the `app` binary.
#[derive(Parser)]
#[command(name = "linterna", about = "Linterna, a game engine for AI agents")]
pub struct Tool {
    #[command(subcommand)]
    pub command: Subcommands,
}

#[derive(Subcommand)]
pub enum Subcommands {
    /// Open a window and run a scenario.
    Run(RunArgs),
    /// Simulate headlessly to a tick and write one PNG.
    Capture(CaptureArgs),
    /// Run full screen with uncapped present for a fixed number of frames and print JSON timings.
    BenchFrames(BenchArgs),
    /// Time skeletal animation on rule 33's bench character and print the figures.
    SkelBench(crate::skel_bench::SkelBenchArgs),
    /// Play a game with W/S and Space for player 1, or Up/Down and Enter for player 2.
    Play(PlayArgs),
    /// Run a game headlessly for a number of ticks and print its hash (optionally recording a replay).
    GameRun(GameRunArgs),
    /// Run a game to a tick and write one PNG of it.
    GameCapture(GameCaptureArgs),
    /// Run a game to a tick and print its state as JSON.
    GameState(GameStateArgs),
    /// Re-run a game replay and report the first tick that differs.
    GameVerify(GameVerifyArgs),
    /// Branch a replay: change config values or inputs from a tick, re-run, and print where the two futures part.
    GameBranch(GameBranchArgs),
    /// Read one JSON agent command per stdin line and print one JSON answer per line, until end of input.
    Repl(RootArgs),
    /// Serve the agent commands as MCP tools over stdin and stdout, for an MCP client to launch.
    Mcp(RootArgs),
    /// Design by goals: evaluate or tune a goals file with a game's bots, reproduce a report or query its replays.
    Goals(GoalsArgs),
    /// Generate levels from room templates headlessly: one seed with a preview, a sweep of seeds, or a benchmark.
    Rooms(crate::rooms_cmd::RoomsArgs),
    /// Build and inspect `.lpak` content packs.
    Pack(crate::pack_cmd::PackArgs),
    /// Play a game online with rollback netplay: host a room and share its code, or join one by code.
    Online(OnlineArgs),
    /// Run the development lobby and relay server (plain ws://, for local play and a LAN).
    NetplayServer(NetplayServerArgs),
}

#[derive(Args, Debug, Clone)]
pub struct OnlineArgs {
    pub game: String,
    /// The relay's base URL: `ws://127.0.0.1:9300` for `linterna netplay-server`, or a deployed `wss://` relay.
    #[arg(long)]
    pub relay: String,
    /// Create a room and print its code; the match starts when the other player joins.
    #[arg(long, conflicts_with = "join", required_unless_present = "join")]
    pub host: bool,
    /// Join the room with this code (case, spaces and dashes do not matter).
    #[arg(long)]
    pub join: Option<String>,
    /// The name the room shows.
    #[arg(long, default_value = "Player")]
    pub name: String,
    /// Play without a window, with scripted inputs, and print JSON lines: the code (host), then the confirmed hash.
    #[arg(long)]
    pub headless: bool,
    /// With `--headless`: stop once this many ticks are confirmed.
    #[arg(long, default_value_t = 600)]
    pub ticks: u32,
    /// With `--headless`: the input script's seed.
    #[arg(long, default_value_t = 1)]
    pub script: u64,
    /// The match seed (the host's is used); random when omitted.
    #[arg(long)]
    pub seed: Option<u32>,
    /// With `--headless`: write the confirmed replay here (and `desync.json` beside it after a desync).
    #[arg(long)]
    pub record: Option<PathBuf>,
}

#[derive(Args, Debug, Clone)]
pub struct NetplayServerArgs {
    /// The address to listen on; `0.0.0.0` serves the LAN.
    #[arg(long, default_value = "127.0.0.1")]
    pub bind: String,
    #[arg(long, default_value_t = 9300)]
    pub port: u16,
}

#[derive(Args, Debug)]
pub struct GoalsArgs {
    #[command(subcommand)]
    pub command: GoalsCommand,
    /// With `evaluate`: time the evaluation on one job and on `--jobs`, and print runs and ticks per second and the
    /// parallel efficiency.
    #[arg(long, global = true)]
    pub bench: bool,
    /// With `evaluate` or `tune`: run on the hosts this file lists (rule 21), each at this checkout's commit.
    #[arg(long, global = true)]
    pub remote: Option<PathBuf>,
}

#[derive(Args, Debug, Clone)]
pub struct WorkerArgs {
    /// Runs in parallel; all cores but one when omitted.
    #[arg(long)]
    pub jobs: Option<u32>,
}

#[derive(Subcommand, Debug)]
pub enum GoalsCommand {
    /// Evaluate the base config of a goals file and write a report; prints the report's path last.
    Evaluate(EvaluateArgs),
    /// Re-run a report's evaluations and check their records and digests.
    Reproduce(ReproduceArgs),
    /// Tune a goals file's parameters toward its goals and write a report; prints the report's path last.
    Tune(TuneArgs),
    /// Run a condition over a report's kept replays: per replay, the first tick it holds and how many ticks it holds.
    Query(QueryArgs),
    /// Run one shard of goal runs for a coordinator: the shard on stdin, `LGW1` lines on stdout (rule 21).
    Worker(WorkerArgs),
}

#[derive(Args, Debug, Clone)]
pub struct TuneArgs {
    /// The goals file (`<name>.goals.json`), with `params` and `budget.max_runs`.
    pub file: PathBuf,
    /// The output folder; `.linterna/goals/<name>-<digest>/` when omitted.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Runs in parallel; all cores but one when omitted.
    #[arg(long)]
    pub jobs: Option<u32>,
}

#[derive(Args, Debug, Clone)]
pub struct QueryArgs {
    /// A report's `report.json`.
    pub report: PathBuf,
    /// `<pointer> <op> <json>`, such as `/score/0 >= 3`.
    pub condition: String,
}

#[derive(Args, Debug, Clone)]
pub struct EvaluateArgs {
    /// The goals file (`<name>.goals.json`).
    pub file: PathBuf,
    /// The output folder; `.linterna/goals/<name>-<digest>/` when omitted.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Runs in parallel; all cores but one when omitted.
    #[arg(long)]
    pub jobs: Option<u32>,
    /// Runs per profile, 1 to 1000000; the file's `budget.runs_per_eval` when omitted.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=1_000_000))]
    pub runs: Option<u32>,
    /// Override one value of the base config: `<json-pointer>=<json>`.
    #[arg(long = "set")]
    pub set: Vec<String>,
}

#[derive(Args, Debug, Clone)]
pub struct ReproduceArgs {
    /// A report's `report.json`.
    pub report: PathBuf,
    /// Runs in parallel; all cores but one when omitted.
    #[arg(long)]
    pub jobs: Option<u32>,
}

/// Where the agent front ends may read and write files.
#[derive(Args, Debug)]
pub struct RootArgs {
    /// Command paths resolve against this directory, and files outside it are refused. Captures default to
    /// `<root>/.linterna/captures`.
    #[arg(long, default_value = ".")]
    pub root: PathBuf,
    /// Include in-development game previews in agent sessions.
    #[arg(long)]
    pub previews: bool,
}

impl RootArgs {
    pub(crate) fn agent_registry(&self, catalog: &crate::Catalog) -> agent::Registry {
        catalog.agent_registry(self.previews)
    }
}

/// Options every game command shares.
#[derive(Args, Debug, Clone)]
pub struct GameOpts {
    /// A config file; the game's built-in default when omitted.
    #[arg(long)]
    pub config: Option<PathBuf>,
    /// Override one config value: `<json-pointer>=<json>`, for example `--set /p2="bot"`. The pointer must exist.
    #[arg(long = "set")]
    pub set: Vec<String>,
    #[arg(long, default_value_t = 1)]
    pub seed: u32,
}

#[derive(Args, Debug)]
pub struct PlayArgs {
    pub game: String,
    #[command(flatten)]
    pub opts: GameOpts,
    /// Optional JSON key/mouse/gamepad bindings file.
    #[arg(long)]
    pub bindings: Option<PathBuf>,
    /// Optional JSON audio config file overriding the game's built-in audio.
    #[arg(long)]
    pub audio: Option<PathBuf>,
    /// Disable audio output and use the silent backend.
    #[arg(long)]
    pub mute: bool,
    /// Open the title and pause menus. Escape pauses play.
    #[arg(long)]
    pub shell: bool,
    /// Load this shell save slot if present and save to it on close.
    #[arg(long, requires = "shell")]
    pub save_slot: Option<String>,
    /// Save the live game's replay to this path when the window closes.
    #[arg(long, conflicts_with_all = ["shell", "replay"])]
    pub record: Option<PathBuf>,
    /// Watch a recorded replay instead of playing.
    #[arg(long, conflicts_with = "shell")]
    pub replay: Option<PathBuf>,
    /// Replay speed: ticks of the recording per real-time tick.
    #[arg(long, default_value_t = 1, requires = "replay")]
    pub speed: u32,
    /// Exit by itself after this many frames (for automated checks).
    #[arg(long, hide = true)]
    pub exit_after_frames: Option<u32>,
}

#[derive(Args, Debug)]
pub struct GameRunArgs {
    pub game: String,
    #[arg(long)]
    pub ticks: u32,
    #[arg(long)]
    pub record: Option<PathBuf>,
    #[command(flatten)]
    pub opts: GameOpts,
}

#[derive(Args, Debug)]
pub struct GameCaptureArgs {
    pub game: String,
    #[arg(long)]
    pub tick: u32,
    #[arg(long)]
    pub out: PathBuf,
    /// The image size; the game's screen size by default (1280x720 for a landscape game).
    #[arg(long, value_parser = parse_size)]
    pub size: Option<[u32; 2]>,
    #[command(flatten)]
    pub opts: GameOpts,
}

#[derive(Args, Debug)]
pub struct GameStateArgs {
    pub game: String,
    #[arg(long)]
    pub tick: u32,
    #[command(flatten)]
    pub opts: GameOpts,
}

#[derive(Args, Debug)]
pub struct GameVerifyArgs {
    pub replay: PathBuf,
}

/// `linterna game-branch`: the agent's `branch` command with the root at the current directory.
#[derive(Args, Debug, Default)]
pub struct GameBranchArgs {
    /// The replay to branch, inside the current directory.
    pub replay: PathBuf,
    /// The tick the change starts at.
    #[arg(long, default_value_t = 0)]
    pub at: u32,
    /// A config override `/pointer=json`, applied from tick 0; repeatable.
    #[arg(long)]
    pub set: Vec<String>,
    /// A JSON file holding the replacement `inputs` (one object, or one per tick).
    #[arg(long)]
    pub inputs: Option<PathBuf>,
    /// How many ticks the replacement inputs cover.
    #[arg(long)]
    pub ticks: Option<u32>,
    /// The last tick compared (the replay's length by default).
    #[arg(long)]
    pub until: Option<u32>,
    /// A tick to diff the two states at; repeatable.
    #[arg(long)]
    pub diff_at: Vec<u32>,
    /// A JSON pointer to compare; repeatable. Any of watch, ignore or ignore-initial compares states, not hashes.
    #[arg(long)]
    pub watch: Vec<String>,
    /// A JSON pointer left out of the comparison; repeatable.
    #[arg(long)]
    pub ignore: Vec<String>,
    /// Ignore every pointer that already differs at tick 0, so a config change is judged by its effects.
    #[arg(long)]
    pub ignore_initial: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ThreadMode {
    Single,
    Multi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CameraMode {
    Arena,
    Follow,
}

impl CameraMode {
    pub fn name(self) -> &'static str {
        match self {
            CameraMode::Arena => "arena",
            CameraMode::Follow => "follow",
        }
    }
}

#[derive(Args, Debug)]
pub struct RunArgs {
    #[arg(long)]
    pub scenario: PathBuf,
    #[arg(long, value_enum, default_value = "multi")]
    pub threads: ThreadMode,
    #[arg(long, value_enum, default_value = "arena")]
    pub camera: CameraMode,
    /// Present without waiting for vertical sync when the display allows it.
    #[arg(long)]
    pub uncapped: bool,
    /// Ignore the keyboard and follow the scenario script.
    #[arg(long)]
    pub scripted: bool,
    /// Exit by itself after this many frames (for automated checks).
    #[arg(long, hide = true)]
    pub exit_after_frames: Option<u32>,
}

/// Parses `WxH` with both sides above zero.
fn parse_size(s: &str) -> Result<[u32; 2], String> {
    let (w, h) = s.split_once('x').ok_or("expected WxH")?;
    let side = |t: &str| {
        t.parse::<u32>()
            .ok()
            .filter(|&n| n > 0)
            .ok_or(format!("bad size {s:?}"))
    };
    Ok([side(w)?, side(h)?])
}

#[derive(Args, Debug)]
pub struct CaptureArgs {
    #[arg(long)]
    pub scenario: PathBuf,
    #[arg(long)]
    pub tick: u32,
    #[arg(long)]
    pub out: PathBuf,
    #[arg(long, value_parser = parse_size, default_value = "1920x1080")]
    pub size: [u32; 2],
    #[arg(long, value_enum, default_value = "arena")]
    pub camera: CameraMode,
    #[arg(long, value_enum, default_value = "multi")]
    pub threads: ThreadMode,
}

#[derive(Args, Debug)]
pub struct BenchArgs {
    #[arg(long)]
    pub scenario: PathBuf,
    #[arg(long, default_value_t = 1200, value_parser = clap::value_parser!(u32).range(1..))]
    pub frames: u32,
    #[arg(long, default_value_t = 240)]
    pub warmup: u32,
    #[arg(long, value_enum, default_value = "arena")]
    pub camera: CameraMode,
    #[arg(long, value_enum, default_value = "multi")]
    pub threads: ThreadMode,
}
