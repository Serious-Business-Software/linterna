//! `linterna game-branch`: the agent's `branch` command on the command line, rooted at the current directory.

use crate::cli::GameBranchArgs;
use agent::{AgentError, Engine, FileRoot, NoProgress, parse_command};
use serde_json::{Value, json};
use std::path::Path;

/// Branches the replay as `args` say and prints the answer as one JSON line; any refusal is an error.
pub fn run(catalog: &crate::Catalog, args: GameBranchArgs) -> anyhow::Result<()> {
    let root = Path::new(".");
    let answer = branch(catalog, root, &args).map_err(|e| anyhow::anyhow!("{}", json!(e)))?;
    println!("{answer}");
    Ok(())
}

/// The `branched` answer as JSON, or the agent error that refused the command.
pub fn branch(
    catalog: &crate::Catalog,
    root: &Path,
    a: &GameBranchArgs,
) -> Result<Value, AgentError> {
    let mut cmd = json!({
        "command": "branch", "path": a.replay, "sets": a.set, "at": a.at, "ticks": a.ticks,
        "until": a.until, "diff_at": a.diff_at, "watch": a.watch, "ignore": a.ignore,
        "ignore_initial": a.ignore_initial,
    });
    if let Some(file) = &a.inputs {
        let path = FileRoot::new(root)?.resolve(file)?;
        let text =
            std::fs::read_to_string(&path).map_err(|e| bad(format!("{}: {e}", path.display())))?;
        let value: Value =
            serde_json::from_str(&text).map_err(|e| bad(format!("{}: {e}", path.display())))?;
        cmd["inputs"] = value;
    }
    let cmd = parse_command(&cmd.to_string())?;
    let mut engine = Engine::with_root(catalog.agent_registry(false), root)?;
    let answer = engine.execute(cmd, &NoProgress)?;
    Ok(serde_json::to_value(answer).expect("an answer is JSON"))
}

fn bad(message: String) -> AgentError {
    AgentError {
        code: agent::ErrorCode::BadInputs,
        message,
        valid: Vec::new(),
    }
}
