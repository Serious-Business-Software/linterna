//! A window's end of the mailbox (contract rule 20). It belongs off the frame thread, and takes one request at a time.

use crate::check::check_name;
use crate::file::{MAX_BYTES, Tool};
use crate::files;
use crate::mailbox::{Action, Mailbox, RENEW, REQUEST, RESULTS, Report, Status, TOOL, file, part};
use crate::shelf::{Shelf, ToolsError};
use std::path::Path;
use std::time::Duration;

/// A request a window has to answer with [`Window::answer`].
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub tool: String,
    pub want: Want,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// Open this tool, which is checked in all that needs no config.
    Open(Tool),
    Close,
}

/// Requests looked at in one turn, so that a flood of bad ones does not stop the renewals.
const TURN: usize = 64;

/// A game's window, live to agents while it takes its turns.
#[derive(Debug)]
pub struct Window {
    mailbox: Mailbox,
    shelf: Shelf,
    game: String,
    name: String,
    beat: Duration,
    /// The token of the request being answered, its tool, and the new tool file it brought.
    taken: Option<(String, String, Option<Tool>)>,
    /// The last request taken, and the tool that is open.
    last: Option<String>,
    open: Option<Report>,
}

impl Window {
    /// Makes the window of `game` known in `dir`, the folder given to `Play::tools`, and removes the files of dead ones.
    /// `now` is Unix time, here and in every other call.
    pub fn start(dir: &Path, game: &str, now: Duration) -> Result<Window, ToolsError> {
        let mailbox = Mailbox::new(dir);
        mailbox.sweep(now)?;
        let plain = |c: char| match c.is_ascii_alphanumeric() {
            true => c,
            false => '-',
        };
        let short: String = game.chars().take(48).map(plain).collect();
        let name = format!("{short}-{}", files::token());
        mailbox.beat(&name, game, now)?;
        Ok(Window {
            mailbox,
            shelf: Shelf::new(dir),
            game: game.into(),
            name,
            beat: now,
            taken: None,
            last: None,
            open: None,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    /// Renews the window's file when it is due, and takes the next request, if none is being answered. A request that is
    /// no request is dropped, and one for a tool file that does not read is answered here.
    pub fn turn(&mut self, now: Duration) -> Result<Option<Asked>, ToolsError> {
        if now.abs_diff(self.beat) >= RENEW {
            let swept = !self.mailbox.has(&format!("{}.json", self.name));
            self.mailbox.beat(&self.name, &self.game, now)?;
            self.beat = now;
            // It was taken for dead, as after a computer slept, so its results are gone.
            if let Some(open) = self.open.clone().filter(|_| swept) {
                self.tell(open)?;
            }
        }
        if self.taken.is_some() {
            return Ok(None);
        }
        for found in self.mailbox.requests(&self.name)?.into_iter().take(TURN) {
            let token = part(&found, &self.name, REQUEST).unwrap_or_default();
            if self.last.as_deref() == Some(token) {
                // Answered, but its file cannot be removed.
                continue;
            }
            let request = self.mailbox.request(&found);
            let Some(request) = request.filter(|r| check_name(&r.tool).is_ok()) else {
                self.drop_request(token);
                continue;
            };
            let read = match request.action {
                Action::Close => Ok(None),
                Action::Open => self.shelf.load(&request.tool).map(Some),
                Action::OpenNew => self.waiting(token).map(Some),
            };
            let new = match &read {
                Ok(tool) if request.action == Action::OpenNew => tool.clone(),
                _ => None,
            };
            self.last = Some(token.into());
            self.taken = Some((token.into(), request.tool.clone(), new));
            match read {
                Ok(tool) => {
                    let (want, tool) = (tool.map_or(Want::Close, Want::Open), request.tool);
                    return Ok(Some(Asked { tool, want }));
                }
                Err(why) => self.answer(Some(Report::refused(&request.tool, &why.to_string())))?,
            }
        }
        Ok(None)
    }

    fn waiting(&self, token: &str) -> Result<Tool, ToolsError> {
        let path = file(&self.name, token, TOOL);
        let text = self.mailbox.text(&path, MAX_BYTES);
        Ok(Tool::parse(&text.map_err(|e| ToolsError::file(&path, e))?)?)
    }

    fn drop_request(&self, token: &str) {
        for kind in [TOOL, REQUEST] {
            self.mailbox.remove(&file(&self.name, token, kind));
        }
    }

    /// A tool's status or edits changed.
    pub fn tell(&mut self, report: Report) -> Result<(), ToolsError> {
        let report = Report {
            request: self.last.clone(),
            ..report
        };
        let path = file(&self.name, &report.tool, RESULTS);
        self.open = match (&self.open, report.status) {
            (_, Status::Open) => Some(report.clone()),
            // A new version that was refused leaves the one before it open.
            (Some(open), Status::Done | Status::Closed) if open.tool == report.tool => None,
            (open, _) => open.clone(),
        };
        self.mailbox.write(&path, &report)
    }

    /// Answers the request [`Window::turn`] gave. A new tool that opened is saved, as it was opened, in place of the one
    /// before. `None` is for a request that changed nothing: the tool's last result stands.
    pub fn answer(&mut self, report: Option<Report>) -> Result<(), ToolsError> {
        let Some((token, tool, new)) = self.taken.take() else {
            return Ok(());
        };
        let last = self.mailbox.report(&self.name, &tool);
        let mut report = report
            .or(last)
            .unwrap_or_else(|| Report::refused(&tool, "it is not open"));
        if let Some(new) = new.filter(|_| report.status == Status::Open)
            && let Err(why) = self.shelf.save(&tool, &new)
        {
            report.reason = Some(format!("open, but not saved: {why}"));
        }
        let told = self.tell(report);
        self.drop_request(&token);
        told
    }

    /// The window is going. Its results stay until the next writer comes.
    pub fn end(self) {
        for found in self.mailbox.requests(&self.name).unwrap_or_default() {
            self.drop_request(part(&found, &self.name, REQUEST).unwrap_or_default());
        }
        self.mailbox.remove(&format!("{}.json", self.name));
    }
}
