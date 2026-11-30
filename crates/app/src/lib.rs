//! The windowed runner and its pure helpers.
#![forbid(unsafe_code)]

pub mod bench_frames;
pub mod capture;
pub mod cli;
pub mod clock;
pub mod gfx;
pub mod keys;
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
    }
}
