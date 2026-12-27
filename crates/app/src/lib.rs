//! The windowed runner and its pure helpers.
#![forbid(unsafe_code)]

pub mod bench_frames;
pub use runtime::{clock, game_keys, game_runner, gamepad, gfx, input_state, keys, stats, view};
pub mod bindings;
pub mod branch_cmd;
pub use agent;
pub use registry::Catalog;
pub mod capture;
pub mod cli;
pub mod game_cmd;
pub mod goals_cmd;
pub mod goals_overlay;
pub mod goals_remote_cmd;
pub mod goals_tune;
#[cfg(not(target_arch = "wasm32"))]
pub mod mcp;
#[cfg(not(target_arch = "wasm32"))]
pub mod online;
#[cfg(not(target_arch = "wasm32"))]
pub mod online_window;
pub mod overrides;
pub mod pack_cmd;
pub mod particles_3d_preview;
pub mod particles_preview;
pub mod registry;
pub mod repl;
pub mod rooms_cmd;
pub mod runner;
pub mod sim_thread;
pub mod skel_bench;
pub mod tool;

/// The shared entry point of the `linterna` binary and its `app` alias.
pub fn main_entry() -> anyhow::Result<()> {
    tool::run(&Catalog::builtin())
}

/// Parses the command line and runs it against `catalog` (see [`tool`]).
fn main_with(catalog: &Catalog) -> anyhow::Result<()> {
    use clap::Parser;
    let executable = std::env::current_exe().ok();
    let names = catalog.bundle_names();
    let tool = match executable
        .as_deref()
        .and_then(|e| cli::bundled_game_in(e, &names))
    {
        Some(game) => cli::Tool::parse_from(
            ["linterna", "play", game]
                .map(std::ffi::OsString::from)
                .into_iter()
                .chain(std::env::args_os().skip(1)),
        ),
        None => cli::Tool::parse(),
    };
    run_tool(catalog, tool)
}

/// Runs a parsed command line against `catalog`.
fn run_tool(catalog: &Catalog, tool: cli::Tool) -> anyhow::Result<()> {
    match tool.command {
        cli::Subcommands::Run(args) => runner::run(args),
        cli::Subcommands::Capture(args) => capture::run_capture(args),
        cli::Subcommands::BenchFrames(args) => bench_frames::run_bench(args),
        cli::Subcommands::SkelBench(args) => skel_bench::run(args),
        cli::Subcommands::GameRun(a) => catalog.dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::GameState(a) => catalog.dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::Play(a) => catalog.dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::GameCapture(a) => catalog.dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::GameVerify(a) => catalog.verify_command(&a.replay),
        cli::Subcommands::GameBranch(a) => branch_cmd::run(catalog, a),
        cli::Subcommands::Repl(a) => repl::run_repl_with_registry(
            &a.root,
            std::io::stdin().lock(),
            std::io::stdout().lock(),
            a.agent_registry(catalog),
        ),
        #[cfg(not(target_arch = "wasm32"))]
        cli::Subcommands::Mcp(a) => mcp::run_mcp_with_registry(&a.root, a.agent_registry(catalog)),
        #[cfg(target_arch = "wasm32")]
        cli::Subcommands::Mcp(_) => anyhow::bail!("linterna mcp is not available on the web"),
        cli::Subcommands::Goals(a) => goals_cmd::run(catalog, a),
        cli::Subcommands::Rooms(a) => rooms_cmd::run(a),
        cli::Subcommands::Pack(a) => pack_cmd::run(a),
        #[cfg(not(target_arch = "wasm32"))]
        cli::Subcommands::Online(a) => online::run(&a),
        #[cfg(not(target_arch = "wasm32"))]
        cli::Subcommands::NetplayServer(a) => online::serve(&a),
        #[cfg(target_arch = "wasm32")]
        cli::Subcommands::Online(_) | cli::Subcommands::NetplayServer(_) => {
            anyhow::bail!("use the web page's online controls on the web")
        }
    }
}
