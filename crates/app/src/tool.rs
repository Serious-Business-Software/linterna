//! The `linterna` command line over any [`Catalog`]: the engine's binary runs it with [`Catalog::builtin`], and a
//! game in its own repository with its own games (`cargo xtask game-run`, `play`, `mcp` ...).

use crate::Catalog;
use std::process::ExitCode;

/// Runs the command line against `catalog`, printing an error as `fn main() -> Result` does.
pub fn main(catalog: Catalog) -> ExitCode {
    match run(&catalog) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e:?}");
            ExitCode::FAILURE
        }
    }
}

/// Parses the command line and runs it against `catalog`. An executable inside an app bundle named after one of the
/// catalog's games plays that game.
pub fn run(catalog: &Catalog) -> anyhow::Result<()> {
    crate::main_with(catalog)
}

/// Runs a parsed command line against `catalog`.
pub fn run_tool(catalog: &Catalog, tool: crate::cli::Tool) -> anyhow::Result<()> {
    crate::run_tool(catalog, tool)
}
