//! Edits made in the panel, and putting them into effect on the running game (rules 6 to 8 and 14 to 16).

use super::{PAUSE, REDO, RESTART, REVERT, ToolPanel, UNDO, control, option, stepper};
use crate::launch::{HostClock, LiveEdit, LiveSession, ProfileStore};
use fixed::Fx;
use game::Game;
use game::widget::UiEvent;
use serde_json::Value;
use std::time::Duration;
use tools::{Block, Edit, History};

/// A try that takes longer than this is the tool's last: from then on a value is tried when its drag ends.
pub const TRY_LIMIT: Duration = Duration::from_millis(8);

/// A control being moved: one edit once it is let go.
pub(super) struct Moving {
    pub block: usize,
    pub value: Value,
    /// The value tried last, whether the game has taken any, and whether it takes none.
    tried: Option<Value>,
    taken: bool,
    untaken: bool,
}

impl<G: Game> ToolPanel<G> {
    pub(super) fn act<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        event: UiEvent,
    ) {
        let blocks = 0..self.tool.blocks.len();
        match event {
            UiEvent::Changed { id: PAUSE, .. } => self.paused = !self.paused,
            UiEvent::Changed { id, value } => {
                let Some(i) = blocks.into_iter().find(|&i| control(i) == id) else {
                    return;
                };
                match &self.steps[i] {
                    Some(steps) => {
                        let value = steps.value(Fx(value).raw().max(0) as u32 >> 16);
                        self.moved(live, i, value);
                    }
                    None => self.set(live, i, Value::Bool(self.values[i] != true)),
                }
            }
            UiEvent::TextCommitted { id, text } => {
                let Some(i) = blocks.into_iter().find(|&i| control(i) == id) else {
                    return;
                };
                match self.tool.blocks[i].typed(&text) {
                    Ok(value) => self.set(live, i, value),
                    Err(why) => self.refused[i] = Some(why.to_string()),
                }
            }
            UiEvent::Activated(UNDO) => _ = self.step(live, History::undo),
            UiEvent::Activated(REDO) => _ = self.step(live, History::redo),
            UiEvent::Activated(REVERT) => _ = self.step(live, History::revert),
            UiEvent::Activated(RESTART) => {
                self.says = live.restart().err().map(|e| e.to_string());
            }
            UiEvent::Activated(id) => {
                self.answer(live, id);
                for i in blocks {
                    let by = [-1, 1][usize::from(stepper(i)[1] == id)];
                    if stepper(i).contains(&id) {
                        if let Some(value) = self.stepped(i, by) {
                            self.set(live, i, value);
                        }
                    } else if let Block::Choice { options, .. } = &self.tool.blocks[i]
                        && let Some(k) = (0..options.len()).find(|&k| option(i, k) == id)
                    {
                        self.set(live, i, options[k].clone());
                    }
                }
            }
            _ => {}
        }
    }

    /// Block `i`'s value `by` steps on from the one shown.
    pub(super) fn stepped(&self, i: usize, by: i32) -> Option<Value> {
        let value = &self.values[i];
        match &self.steps[i] {
            Some(steps) => steps.stepped(value, by).map(|k| steps.value(k)),
            None => self.tool.blocks[i].stepped(value, by),
        }
    }

    /// Block `i` was moved to `value`, and is not let go yet.
    pub(super) fn moved<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        i: usize,
        value: Value,
    ) {
        if self.moving.as_ref().is_some_and(|m| m.block != i) {
            self.let_go(live);
        }
        match &mut self.moving {
            Some(moving) => moving.value = value,
            moving => {
                *moving = Some(Moving {
                    block: i,
                    value,
                    tried: None,
                    taken: false,
                    untaken: false,
                });
            }
        }
    }

    /// Offers the value of a control being moved to the game, at most once a frame.
    pub(super) fn try_moving<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        now: &mut impl FnMut() -> Duration,
    ) {
        let Some(moving) = self
            .moving
            .as_mut()
            .filter(|m| !self.slow && !m.untaken && m.tried.as_ref() != Some(&m.value))
        else {
            return;
        };
        let (i, value) = (moving.block, moving.value.clone());
        moving.tried = Some(value.clone());
        let mut history = self.history.clone();
        history.edit(self.tool.blocks[i].pointer(), value);
        let config = history.config(&self.base).unwrap_or_default();
        let began = now();
        let tried = live.try_config(config);
        self.slow = now().saturating_sub(began) > TRY_LIMIT;
        self.refused[i] = None;
        match tried {
            Ok(taken) => {
                (moving.taken, moving.untaken) = (moving.taken || taken, !taken);
                self.retuned |= taken;
            }
            Err(why) => self.refused[i] = Some(why.to_string()),
        }
    }

    /// Ends the edit of a control that was let go.
    pub(super) fn let_go<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
    ) {
        if let Some(moving) = self.moving.take() {
            self.edit(live, moving.block, moving.value, moving.taken);
        }
    }

    fn set<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        i: usize,
        value: Value,
    ) {
        self.edit(live, i, value, false);
    }

    /// One finished edit. `taken` says the game has tried values of it, which it gives back if this one is refused or
    /// is where the edit began.
    fn edit<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        i: usize,
        value: Value,
        taken: bool,
    ) {
        let mut history = self.history.clone();
        let edited = history.edit(self.tool.blocks[i].pointer(), value).is_some();
        let refused = match edited {
            true => self.put(live, history).err(),
            false => None,
        };
        if taken
            && (refused.is_some() || !edited)
            && let Err(why) = self.put(live, self.history.clone())
        {
            self.says = Some(why);
        }
        self.refused[i] = refused;
    }

    /// Goes along the history, as undo does. `false` when the game refuses where that leads.
    pub(super) fn step<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        change: impl FnOnce(&mut History) -> Vec<Edit>,
    ) -> bool {
        let mut history = self.history.clone();
        if change(&mut history).is_empty() {
            return true;
        }
        let put = self.put(live, history);
        let done = put.is_ok();
        self.says = put.err().or(self.says.take());
        done
    }

    /// Puts `history`'s config into effect and keeps `history`, or gives the game's reason with nothing changed.
    pub(super) fn put<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        history: History,
    ) -> Result<(), String> {
        let config = history.config(&self.base).unwrap_or_default();
        let done = match self.replaced {
            true => LiveEdit::Unchanged,
            false => live.edit_config(config).map_err(|e| e.to_string())?,
        };
        self.retuned |= done == LiveEdit::Retuned;
        self.says = match done {
            LiveEdit::Restarted(why) => Some(format!("Restarted: {why}")),
            _ => None,
        };
        self.history = history;
        self.refused.fill(None);
        Ok(())
    }
}
