//! The agent's end of the mailbox (contract rules 18 to 21). It never writes the config file.

use crate::check::check_name;
use crate::file::Tool;
use crate::files;
use crate::history::Edit;
use crate::mailbox::{Action, Mailbox, REQUEST, RESULTS, Request, Status, TOOL, file, part};
use crate::shelf::{Shelf, ToolsError};
use serde::Serialize;
use std::path::Path;
use std::time::Duration;

/// What became of a tool: small, whatever the tool and the game are.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Answer {
    pub name: String,
    pub status: Status,
    /// At most one for each pointer: its value when the tool opened, and now.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<Edit>,
    /// Whether the config file has the edits.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub applied: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
}

/// Asks the windows that play with the tools in one folder. `window` names one of several, and `now` is Unix time.
#[derive(Clone, Debug)]
pub struct Caller {
    mailbox: Mailbox,
    shelf: Shelf,
}

impl Caller {
    /// `dir` is the folder given to `Play::tools`. The caller has checked that it may use it.
    pub fn new(dir: &Path) -> Caller {
        Caller {
            mailbox: Mailbox::new(dir),
            shelf: Shelf::new(dir),
        }
    }

    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    /// Asks the window of the tool's game to open `tool` as `name`, or the saved tool of that name. With no live window a
    /// given `tool` is saved, and the error says so.
    pub fn open(
        &self,
        name: &str,
        tool: Option<&Tool>,
        window: Option<&str>,
        now: Duration,
    ) -> Result<Answer, ToolsError> {
        check_name(name)?;
        let game = match tool {
            Some(tool) => {
                tool.check()?;
                tool.game.clone()
            }
            None => self.shelf.load(name)?.game,
        };
        let window = match (self.window(&game, window, now), tool) {
            (Err(ToolsError::NoWindow { game, .. }), Some(tool)) => {
                self.shelf.save(name, tool)?;
                return Err(ToolsError::NoWindow { game, saved: true });
            }
            (window, _) => window?,
        };
        let Some(tool) = tool else {
            return self.ask(name, Action::Open, window, files::token(), now);
        };
        // The tool goes first, so that it is there when the window reads the request.
        let token = files::token();
        self.mailbox.write(&file(&window, &token, TOOL), tool)?;
        self.ask(name, Action::OpenNew, window, token, now)
    }

    /// Asks the window that has the tool `name` open to close it, which asks there about edits not applied.
    /// Where none has, the window of the saved tool's game is asked.
    pub fn close(
        &self,
        name: &str,
        window: Option<&str>,
        now: Duration,
    ) -> Result<Answer, ToolsError> {
        check_name(name)?;
        let open = self.result(name, window, now).ok();
        let open = open.filter(|a| a.status == Status::Open);
        let window = match open.and_then(|answer| answer.window) {
            Some(open) => open,
            None => self.window(&self.shelf.load(name)?.game, window, now)?,
        };
        self.ask(name, Action::Close, window, files::token(), now)
    }

    /// The tool's status and net edits, in the window named, or in the one live window that has had it, or else in the
    /// last window that did.
    pub fn result(
        &self,
        name: &str,
        window: Option<&str>,
        now: Duration,
    ) -> Result<Answer, ToolsError> {
        check_name(name)?;
        let live = self.windows(None, now)?;
        let files = self.mailbox.files()?;
        let mut waits: Vec<&str> = Vec::new();
        let mut had: Vec<&str> = Vec::new();
        for found in &files {
            let w = found.split('.').next().unwrap_or_default();
            let request = part(found, w, REQUEST).and_then(|_| self.mailbox.request(found));
            if request.is_some_and(|request| request.tool == name) {
                waits.push(w);
            }
            if part(found, w, RESULTS) == Some(name) {
                had.push(w);
            }
        }
        had.extend(&waits);
        had.sort();
        had.dedup();
        had.retain(|w| window.is_none_or(|window| window == *w));
        let is_live = |w: &str| live.iter().any(|l| l == w);
        let alive: Vec<&str> = had.iter().copied().filter(|w| is_live(w)).collect();
        if alive.len() > 1 {
            return Err(ToolsError::Windows(
                alive.into_iter().map(Into::into).collect(),
            ));
        }
        let latest = had
            .iter()
            .max_by_key(|w| self.mailbox.time(&file(w, name, RESULTS)));
        let w = alive.first().or(latest);
        let w = *w.ok_or_else(|| ToolsError::NoResult(name.into()))?;
        // The requests were read first: the window writes a result before it takes its request away.
        let report = self.mailbox.report(w, name);
        let mut answer = match report.filter(|_| !(is_live(w) && waits.contains(&w))) {
            Some(report) => Answer {
                name: name.into(),
                status: report.status,
                edits: report.edits,
                applied: report.applied,
                reason: report.reason,
                window: Some(w.into()),
            },
            None => requested(name, w),
        };
        if !is_live(w) && matches!(answer.status, Status::Open | Status::Requested) {
            (answer.status, answer.reason) = (Status::Closed, Some("its window is gone".into()));
        }
        Ok(answer)
    }

    fn ask(
        &self,
        name: &str,
        action: Action,
        window: String,
        token: String,
        now: Duration,
    ) -> Result<Answer, ToolsError> {
        let request = Request {
            tool: name.into(),
            action,
        };
        self.mailbox
            .write(&file(&window, &token, REQUEST), &request)?;
        self.mailbox.sweep(now)?;
        Ok(requested(name, &window))
    }

    /// The live window of `game` to ask: the one named, or the only one.
    fn window(
        &self,
        game: &str,
        window: Option<&str>,
        now: Duration,
    ) -> Result<String, ToolsError> {
        let mut names = self.windows(Some(game), now)?;
        if let Some(window) = window {
            let found = names.into_iter().find(|name| name == window);
            return found.ok_or_else(|| ToolsError::NotLive(window.into()));
        }
        match names.len() {
            0 => {
                self.mailbox.sweep(now)?;
                let (game, saved) = (game.into(), false);
                Err(ToolsError::NoWindow { game, saved })
            }
            1 => Ok(names.remove(0)),
            _ => Err(ToolsError::Windows(names)),
        }
    }

    /// The live windows of `game`, or of every game, by name.
    pub fn windows(&self, game: Option<&str>, now: Duration) -> Result<Vec<String>, ToolsError> {
        let mut live = self.mailbox.windows(now)?;
        live.retain(|(_, of)| game.is_none_or(|game| game == of));
        Ok(live.into_iter().map(|(name, _)| name).collect())
    }
}

fn requested(name: &str, window: &str) -> Answer {
    Answer {
        name: name.into(),
        status: Status::Requested,
        edits: Vec::new(),
        applied: false,
        reason: None,
        window: Some(window.into()),
    }
}
