//! The windowed runner and its pure helpers.
#![forbid(unsafe_code)]

pub mod bench_frames;
pub mod bindings;
pub mod capture;
pub mod cli;
pub mod clock;
pub mod game_cmd;
pub mod game_keys;
pub mod game_runner;
pub mod gamepad;
pub mod gfx;
pub mod input_state;
pub mod keys;
#[cfg(not(target_arch = "wasm32"))]
pub mod mcp;
pub mod overrides;
pub mod registry;
pub mod repl;
pub mod runner;
pub mod stats;
pub mod view;

/// The shared entry point of the `linterna` binary and its `app` alias.
pub fn main_entry() -> anyhow::Result<()> {
    use clap::Parser;
    match cli::Tool::parse().command {
        cli::Subcommands::Run(args) => runner::run(args),
        cli::Subcommands::Capture(args) => capture::run_capture(args),
        cli::Subcommands::BenchFrames(args) => bench_frames::run_bench(args),
        cli::Subcommands::GameRun(a) => registry::dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::GameState(a) => registry::dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::Play(a) => registry::dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::GameCapture(a) => registry::dispatch(&a.game.clone(), a.into()),
        cli::Subcommands::GameVerify(a) => registry::verify_command(&a.replay),
        cli::Subcommands::Repl(a) => {
            repl::run_repl(&a.root, std::io::stdin().lock(), std::io::stdout().lock())
        }
        #[cfg(not(target_arch = "wasm32"))]
        cli::Subcommands::Mcp(a) => mcp::run_mcp(&a.root),
        #[cfg(target_arch = "wasm32")]
        cli::Subcommands::Mcp(_) => anyhow::bail!("linterna mcp is not available on the web"),
    }
}
