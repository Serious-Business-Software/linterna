//! The `tool` command: on-demand tools, over the mailbox the game's window reads (on-demand tools contract, rules 18, 19
//! and 21). It reads and writes only the folder's `tools/` and `.linterna/live/`, never the config file.

use super::{Engine, error};
use crate::command::{ToolAction, ToolAnswer, ToolArgs};
use crate::{AgentError, ErrorCode, Response};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tools::{Caller, Tool, ToolsError};

/// Unix time, by which a window counts as live. The only clock here: nothing in a session or replay is told it.
pub(super) fn unix_time() -> Duration {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default()
}

impl Engine {
    pub(super) fn tool(&self, action: ToolAction, args: ToolArgs) -> Result<Response, AgentError> {
        let given = args.dir.as_deref().unwrap_or(Path::new("."));
        let dir = self.resolve(given)?;
        if !dir.is_dir() {
            let why = "is not a folder. Give the one the game passes to Play::tools";
            let message = format!("dir {} {why}", given.display());
            return Err(error(ErrorCode::Path, message));
        }
        let (caller, now) = (Caller::new(&dir), (self.unix_time)());
        let answer = answer(&caller, action, &args, now);
        let answer = answer.map_err(|why| refusal(why, &caller, &dir, action, &args, now))?;
        Ok(Response::Tool { answer })
    }
}

fn answer(
    caller: &Caller,
    action: ToolAction,
    args: &ToolArgs,
    now: Duration,
) -> Result<ToolAnswer, ToolsError> {
    let (shelf, window) = (caller.shelf(), args.window.as_deref());
    // An empty name is refused as any bad name is, with what a name may be.
    let name = args.name.as_deref().unwrap_or_default();
    let mut out = ToolAnswer::default();
    let said = match action {
        ToolAction::Open => {
            let tool = args.tool.clone().map(Tool::from_value).transpose()?;
            caller.open(name, tool.as_ref(), window, now)?
        }
        ToolAction::Result => caller.result(name, window, now)?,
        ToolAction::Close => caller.close(name, window, now)?,
        ToolAction::List => {
            out.tools = Some(shelf.list(args.game.as_deref())?);
            return Ok(out);
        }
        ToolAction::Delete => {
            shelf.delete(name)?;
            (out.name, out.deleted) = (Some(name.into()), true);
            return Ok(out);
        }
        ToolAction::Prefs => {
            let prefs = match &args.prefs {
                Some(fields) => shelf.set_prefs(fields)?,
                None => shelf.prefs()?,
            };
            out.prefs = serde_json::to_value(prefs).ok();
            return Ok(out);
        }
    };
    Ok(ToolAnswer {
        name: Some(said.name),
        status: Some(said.status),
        edits: said.edits,
        applied: said.applied,
        reason: said.reason,
        window: said.window,
        ..out
    })
}

/// What went wrong, for an agent that has to put it right.
fn refusal(
    why: ToolsError,
    caller: &Caller,
    dir: &Path,
    action: ToolAction,
    args: &ToolArgs,
    now: Duration,
) -> AgentError {
    let windows = |game: Option<&str>| caller.windows(game, now).unwrap_or_default();
    let (mut code, mut message) = (ErrorCode::BadInputs, why.to_string());
    let valid = match why {
        ToolsError::Tool(why) => {
            let what = match (why.field.as_str(), action) {
                ("name", _) => "",
                (_, ToolAction::Prefs) => "the preferences are refused, at ",
                _ => "the tool is refused, at ",
            };
            message = format!("{what}{why}. Nothing changed: correct that and ask again");
            why.valid
        }
        ToolsError::NoTool(_) => {
            let list = caller.shelf().list(None).unwrap_or_default();
            list.into_iter().map(|tool| tool.name).collect()
        }
        ToolsError::File(..) => {
            code = ErrorCode::Io;
            Vec::new()
        }
        ToolsError::NoWindow { .. } => {
            code = ErrorCode::NoWindow;
            let dir = dir.display();
            message += &format!(
                ". This looked in {dir}: if the game gives Play::tools another folder, pass that as \"dir\""
            );
            let others = windows(None);
            if !others.is_empty() {
                let others = others.join(", ");
                message += &format!(". Windows of other games are live: {others}");
            }
            Vec::new()
        }
        ToolsError::Windows(names) => {
            message = "several windows are open, so name one as \"window\"".into();
            names
        }
        ToolsError::NotLive(_) => {
            let name = args.name.as_deref().unwrap_or_default();
            let given = args.tool.as_ref().and_then(|tool| tool["game"].as_str());
            let saved = || Some(caller.shelf().load(name).ok()?.game);
            let game = given.map(String::from).or_else(saved);
            windows(game.as_deref())
        }
        ToolsError::NoResult(_) if args.window.is_some() => windows(None),
        ToolsError::NoResult(_) => Vec::new(),
    };
    AgentError {
        code,
        message,
        valid,
    }
}
