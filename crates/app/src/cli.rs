//! Command line arguments.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "app", about = "The horde engine")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Open a window and run a scenario.
    Run(RunArgs),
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
