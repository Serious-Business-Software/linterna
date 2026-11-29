#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use std::process::ExitCode;
use xtask::gate::{self, GateArgs};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the merge gate.
    Gate(GateArgs),
}

fn main() -> anyhow::Result<ExitCode> {
    let Command::Gate(args) = Cli::parse().command;
    Ok(if gate::run(&args)? {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
