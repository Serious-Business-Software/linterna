//! The edits made in an open tool (contract rules 6, 7 and 9): undo, redo, revert, and what Apply writes.

use crate::file::{Block, Tool, ToolError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;

/// The most steps a [`History`] can undo. A longer one forgets its oldest.
pub const MAX_HISTORY: usize = 256;

/// One change of one value: its pointer, and the value before and after.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Edit {
    pub path: String,
    pub old: Value,
    pub new: Value,
}

/// The values one block's pointer has had. All but `file` are as the completed config has them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Slot {
    pub opened: Value,
    /// The value the file last gave the game.
    pub saved: Value,
    pub live: Value,
    /// The file's own value, `None` where it lacks the pointer.
    pub file: Option<Value>,
    /// What the file says now, if that conflicts with an unapplied edit: its own value, and the one it gives the game.
    pub theirs: Option<(Option<Value>, Value)>,
}

/// The edits made since a tool opened, and the values they leave at its pointers.
///
/// It checks no value against the game. Where the game may refuse one, clone the history, change the clone, try
/// [`History::config`] on the game, and keep the clone only if the game accepts it.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    pub(crate) tool: Tool,
    /// One to each of the tool's blocks.
    pub(crate) slots: Vec<Slot>,
    /// Each step is one or more edits of different pointers. Those from `done` on are undone.
    steps: VecDeque<Vec<Edit>>,
    done: usize,
}

impl History {
    /// Opens a tool on `config`, the running config completed with the game's defaults, which it must fit
    /// ([`Tool::check_config`]). `file` is the config file as parsed, with only what it says itself.
    pub fn new(tool: &Tool, config: &Value, file: &Value) -> Result<History, ToolError> {
        tool.check_config(config)?;
        let slot = |block: &Block| {
            let value = config.pointer(block.pointer()).expect("checked above");
            Slot {
                opened: value.clone(),
                saved: value.clone(),
                live: value.clone(),
                file: file.pointer(block.pointer()).cloned(),
                theirs: None,
            }
        };
        Ok(History {
            slots: tool.blocks.iter().map(slot).collect(),
            tool: tool.clone(),
            steps: VecDeque::new(),
            done: 0,
        })
    }

    /// Records one finished edit. `None`, with nothing recorded, when the value ends where it began or no block names
    /// `path`.
    pub fn edit(&mut self, path: &str, new: Value) -> Option<Edit> {
        let (block, slot) = self.pairs().find(|(block, _)| block.pointer() == path)?;
        if block.same(&slot.live, &new) {
            return None;
        }
        let edit = change(block, &slot.live, &new);
        self.record(vec![edit.clone()]);
        Some(edit)
    }

    pub fn can_undo(&self) -> bool {
        self.done > 0
    }

    pub fn can_redo(&self) -> bool {
        self.done < self.steps.len()
    }

    /// Takes back the last step and gives the change that made, empty when there is no step.
    pub fn undo(&mut self) -> Vec<Edit> {
        let Some(last) = self.done.checked_sub(1) else {
            return Vec::new();
        };
        let back = |edit: Edit| Edit {
            path: edit.path,
            old: edit.new,
            new: edit.old,
        };
        self.done = last;
        let step = self.steps[last].iter().cloned().map(back).collect();
        self.put(step)
    }

    /// Makes the last undone step again and gives the change that made, empty when there is none.
    pub fn redo(&mut self) -> Vec<Edit> {
        let Some(step) = self.steps.get(self.done).cloned() else {
            return Vec::new();
        };
        self.done += 1;
        self.put(step)
    }

    /// Returns every pointer to its value when the tool opened, as one step.
    pub fn revert(&mut self) -> Vec<Edit> {
        self.go_to(|slot| &slot.opened)
    }

    /// Returns every pointer to the value last written to the file, as one step. Where that is in conflict, it is theirs.
    pub fn discard(&mut self) -> Vec<Edit> {
        self.slots.iter_mut().for_each(Slot::settle);
        self.go_to(|slot| &slot.saved)
    }

    /// The net change since the last write, which is what Apply writes: at most one edit a pointer.
    pub fn unapplied(&self) -> Vec<Edit> {
        self.net(|slot| &slot.saved)
    }

    /// The net change since the tool opened: at most one edit a pointer.
    pub fn since_open(&self) -> Vec<Edit> {
        self.net(|slot| &slot.opened)
    }

    /// Takes note that Apply wrote the edits. `file` is the text it wrote, parsed.
    pub fn applied(&mut self, file: &Value) {
        for (block, slot) in self.tool.blocks.iter().zip(&mut self.slots) {
            slot.saved = slot.live.clone();
            slot.file = file.pointer(block.pointer()).cloned();
            slot.theirs = None;
        }
    }

    /// `config` with the edited values in it. `None` when it lacks one of the tool's pointers.
    pub fn config(&self, config: &Value) -> Option<Value> {
        let mut config = config.clone();
        for (block, slot) in self.pairs() {
            *config.pointer_mut(block.pointer())? = slot.live.clone();
        }
        Some(config)
    }

    pub(crate) fn pairs(&self) -> impl Iterator<Item = (&Block, &Slot)> {
        self.tool.blocks.iter().zip(&self.slots)
    }

    fn net(&self, from: fn(&Slot) -> &Value) -> Vec<Edit> {
        self.pairs()
            .filter(|(block, slot)| !block.same(from(slot), &slot.live))
            .map(|(block, slot)| change(block, from(slot), &slot.live))
            .collect()
    }

    /// Goes to exactly these values, so a 16 that was a 16.0 becomes one again.
    fn go_to(&mut self, to: fn(&Slot) -> &Value) -> Vec<Edit> {
        let step = self
            .pairs()
            .filter(|(_, slot)| *to(slot) != slot.live)
            .map(|(block, slot)| change(block, &slot.live, to(slot)))
            .collect();
        self.record(step)
    }

    pub(crate) fn record(&mut self, step: Vec<Edit>) -> Vec<Edit> {
        if step.is_empty() {
            return step;
        }
        self.steps.truncate(self.done);
        self.steps.push_back(step.clone());
        if self.steps.len() > MAX_HISTORY {
            self.steps.pop_front();
        }
        self.done = self.steps.len();
        self.put(step)
    }

    fn put(&mut self, step: Vec<Edit>) -> Vec<Edit> {
        for (block, slot) in self.tool.blocks.iter().zip(&mut self.slots) {
            if let Some(edit) = step.iter().find(|edit| edit.path == block.pointer()) {
                slot.live = edit.new.clone();
            }
        }
        step
    }
}

pub(crate) fn change(block: &Block, old: &Value, new: &Value) -> Edit {
    Edit {
        path: block.pointer().into(),
        old: old.clone(),
        new: new.clone(),
    }
}
