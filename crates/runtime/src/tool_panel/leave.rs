//! Apply, leaving with unapplied edits, and changes to the config file (rules 9 to 12). The panel asks and keeps the
//! history; its window reads and writes the file.

use super::{APPLY, CANCEL, DISCARD, DONE, SAVE_BEFORE, ToolPanel};
use crate::launch::{HostClock, LiveSession, ProfileStore};
use game::{Game, WidgetId};
use serde_json::Value;
use tools::{ApplyError, History};

/// What the user asked of the panel that its window has to do, once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Write [`ToolPanel::file_text`] of the config file's text to it, once the game accepts it, and answer with
    /// [`ToolPanel::applied`].
    Apply,
    /// Close the panel, and go on with what [`ToolPanel::leave`] was asked for.
    Close,
    /// Save the replay of [`LiveSession::before_edits`].
    SaveBefore,
    /// Cancel: the panel stays open, and what [`ToolPanel::leave`] was asked for is off.
    Stay,
}

impl<G: Game> ToolPanel<G> {
    /// Something would close the panel. `true` when it may close now; otherwise it asks about its unapplied edits, and
    /// a later frame has [`Ask::Close`] or [`Ask::Stay`].
    pub fn leave<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
    ) -> bool {
        self.end_input();
        self.let_go(live);
        self.leaving = !self.history.unapplied().is_empty();
        self.done &= !self.leaving;
        !self.leaving
    }

    /// A loaded save, with a config of its own, took the session's place. As [`ToolPanel::leave`], but there is no
    /// Cancel, and nothing the panel does reaches the game from now on.
    pub fn save_loaded(&mut self) -> bool {
        self.end_input();
        (self.replaced, self.moving) = (true, None);
        self.leaving = !self.history.unapplied().is_empty();
        !self.leaving
    }

    /// Whether Done closed the panel, and not one of the other ways out.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Ends a held arrow key and the typing of a number, which is no edit before Enter.
    fn end_input(&mut self) {
        (self.input.run, self.input.typing) = (None, false);
        self.host.blur();
    }

    /// `text`, the config file as it is now, with the unapplied edits in it. No other byte changes.
    pub fn file_text(&self, text: &str) -> Result<String, ApplyError> {
        let config = self.history.config(&self.base).unwrap_or_default();
        self.history.apply_to(text, &config)
    }

    /// The answer to [`Ask::Apply`]: the file as written, parsed, or why it was not. `true` when the panel closes now.
    pub fn applied(&mut self, written: Result<&Value, String>) -> bool {
        let closing = std::mem::take(&mut self.closing);
        self.says = match written {
            Ok(file) => {
                self.history.applied(file);
                (self.leaving, self.done) = (self.leaving && !closing, closing);
                return closing;
            }
            Err(why) => Some(format!("Not applied: {why}")),
        };
        false
    }

    /// The config file changed on disk (rule 12): it as parsed, or why it does not. Changes where nothing is unapplied
    /// reach the game; the others are asked about. When the game or the tool refuses the file, everything stays.
    pub fn file_changed<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        file: Result<Value, String>,
    ) {
        self.let_go(live);
        let read = file.and_then(|file| {
            let config = serde_json::from_value::<G::Config>(file.clone());
            let config = config.and_then(serde_json::to_value);
            let config = config.map_err(|e| e.to_string())?;
            let mut history = self.history.clone();
            history.read(&file, &config).map_err(|e| e.to_string())?;
            let base = std::mem::replace(&mut self.base, config);
            self.put(live, history).inspect_err(|_| self.base = base)
        });
        if let Err(why) = read {
            self.says = Some(format!("Config file not used: {why}"));
        }
    }

    /// Acts on a button of this file's, if `id` is one.
    pub(super) fn answer<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        id: WidgetId,
    ) {
        if [APPLY, DONE, DISCARD].contains(&id) {
            // What is still held is an edit too.
            self.input.run = None;
            self.let_go(live);
        }
        match id {
            APPLY => self.asks.push(Ask::Apply),
            SAVE_BEFORE => self.asks.push(Ask::SaveBefore),
            DONE if self.history.unapplied().is_empty() => {
                self.done = true;
                self.asks.push(Ask::Close);
            }
            DONE => {
                self.closing = true;
                self.asks.push(Ask::Apply);
            }
            DISCARD if self.step(live, History::discard) => self.asks.push(Ask::Close),
            CANCEL => {
                self.leaving = false;
                self.asks.push(Ask::Stay);
            }
            _ => {}
        }
        for conflict in self.history.conflicts() {
            let i = (self.tool.blocks.iter()).position(|b| b.pointer() == conflict.path);
            let [mine, theirs] = super::answers(i.unwrap_or_default());
            if id == mine {
                self.history.keep_mine(&conflict.path);
            } else if id == theirs {
                self.step(live, |history| history.take_theirs(&conflict.path));
            }
        }
    }
}
