//! The windowed runner and its pure helpers.
#![forbid(unsafe_code)]

pub mod bench_frames;
pub use runtime::{clock, game_keys, game_runner, gamepad, gfx, input_state, keys, stats, view};
pub mod bindings;
pub mod capture;
pub mod cli;
pub mod game_cmd;
#[cfg(not(target_arch = "wasm32"))]
pub mod mcp;
pub mod overrides;
pub mod particles_preview;
pub mod registry;
pub mod repl;
pub mod runner;
pub mod sim_thread;
pub mod survival_bench;
pub mod survival_bots;

/// The shared entry point of the `linterna` binary and its `app` alias.
pub fn main_entry() -> anyhow::Result<()> {
    use clap::Parser;
    let executable = std::env::current_exe().ok();
    let tool = match executable.as_deref().and_then(cli::bundled_game) {
        Some(game) => cli::Tool::parse_from(
            ["linterna", "play", game]
                .map(std::ffi::OsString::from)
                .into_iter()
                .chain(std::env::args_os().skip(1)),
        ),
        None => cli::Tool::parse(),
    };
    match tool.command {
        cli::Subcommands::Run(args) => runner::run(args),
        cli::Subcommands::Capture(args) => capture::run_capture(args),
        cli::Subcommands::BenchFrames(args) => bench_frames::run_bench(args),
        cli::Subcommands::GameRun(a) => registry::dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::GameState(a) => registry::dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::Play(a) => registry::dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::GameCapture(a) => registry::dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::GameVerify(a) => registry::verify_command(&a.replay),
        cli::Subcommands::Repl(a) => repl::run_repl_with_registry(
            &a.root,
            std::io::stdin().lock(),
            std::io::stdout().lock(),
            a.agent_registry(),
        ),
        #[cfg(not(target_arch = "wasm32"))]
        cli::Subcommands::Mcp(a) => mcp::run_mcp_with_registry(&a.root, a.agent_registry()),
        #[cfg(target_arch = "wasm32")]
        cli::Subcommands::Mcp(_) => anyhow::bail!("linterna mcp is not available on the web"),
        cli::Subcommands::SurvivalBots(a) => survival_bots::run_cli(a),
        cli::Subcommands::SurvivalBench(a) => survival_bench::run_cli(a),
    }
}
