#![forbid(unsafe_code)]
use app::cli::{Cli, Command};
use clap::Parser;

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Run(args) => anyhow::bail!(
            "the window is not wired up yet: {}",
            args.scenario.display()
        ),
    }
}
