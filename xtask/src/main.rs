#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use xtask::Tier;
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
    /// Build the browser versions of Pong and Lantern into dist/web/pong/ and dist/web/lantern/.
    Web,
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
}

fn main() -> anyhow::Result<ExitCode> {
    let ok = match Cli::parse().command {
        Command::Gate(args) => gate::run(&args)?,
        Command::Web => {
            xtask::web::build(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())?;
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
    };
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
