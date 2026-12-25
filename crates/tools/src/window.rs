//! A window's end of the mailbox (contract rule 20). It belongs off the frame thread.

use crate::files;
use crate::mailbox::{Mailbox, RENEW};
use crate::shelf::ToolsError;
use std::path::Path;
use std::time::Duration;

/// A game's window, live to agents while it takes its turns.
#[derive(Debug)]
pub struct Window {
    mailbox: Mailbox,
    game: String,
    name: String,
    beat: Duration,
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
            game: game.into(),
            name,
            beat: now,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Renews the window's file when it is due.
    pub fn turn(&mut self, now: Duration) -> Result<(), ToolsError> {
        if now.abs_diff(self.beat) >= RENEW {
            self.mailbox.beat(&self.name, &self.game, now)?;
            self.beat = now;
        }
        Ok(())
    }

    /// The window is going.
    pub fn end(self) {
        self.mailbox.remove(&format!("{}.json", self.name));
    }
}
