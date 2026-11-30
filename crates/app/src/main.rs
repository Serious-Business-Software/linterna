#![forbid(unsafe_code)]
use app::cli::{Subcommands, Tool};
use clap::Parser;

fn main() -> anyhow::Result<()> {
    match Tool::parse().command {
        Subcommands::Run(args) => app::runner::run(args),
        Subcommands::Capture(args) => app::capture::run_capture(args),
        Subcommands::BenchFrames(args) => app::bench_frames::run_bench(args),
    }
}
