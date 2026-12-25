//! Changes to the config file while a tool is open (contract rule 12), and the text Apply writes (rules 9 and 10).

use crate::file::{Block, ToolError};
use crate::history::{Edit, History, Slot, change};
use crate::splice::{SpliceError, splice};
use serde_json::Value;

/// A change on disk at a pointer with an unapplied edit: the live value, and the one the file now gives the game.
/// [`History::keep_mine`] and [`History::take_theirs`] answer it.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub path: String,
    pub mine: Value,
    pub theirs: Value,
}

/// Why Apply may not write.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ApplyError {
    #[error("{0:?} also changed in the file: keep yours or take theirs first")]
    Conflict(String),
    #[error("{0:?} changed in the file, which has not been read since")]
    Changed(String),
    #[error(transparent)]
    Splice(#[from] SpliceError),
}

impl Slot {
    /// Makes what the file says now, where that was in conflict, the value edits are measured from.
    pub fn settle(&mut self) {
        if let Some((file, saved)) = self.theirs.take() {
            (self.file, self.saved) = (file, saved);
        }
    }

    /// Whether the file's own value is another than the one noted. This and not the completed config is compared, so a
    /// 16.0 that the game reads as 16 is no change.
    fn changed(&self, block: &Block, file: Option<&Value>) -> bool {
        match (&self.file, file) {
            (Some(a), Some(b)) => !block.same(a, b),
            (a, b) => a.is_some() != b.is_some(),
        }
    }
}

impl History {
    /// Takes in a newly read file: `file` as parsed, and `config` as the game completes it. A change at a pointer with an
    /// unapplied edit becomes a [`Conflict`]; the others are taken in as one step, which is returned. The game's new
    /// config is then [`History::config`] of `config`.
    ///
    /// On an error, for a config the tool does not fit, nothing changes.
    pub fn read(&mut self, file: &Value, config: &Value) -> Result<Vec<Edit>, ToolError> {
        self.tool.check_config(config)?;
        let mut taken = Vec::new();
        for (block, slot) in self.tool.blocks.iter().zip(&mut self.slots) {
            let own = file.pointer(block.pointer());
            let value = config.pointer(block.pointer()).expect("checked above");
            let unapplied = !block.same(&slot.saved, &slot.live);
            let differs = !block.same(&slot.live, value);
            let changed = slot.changed(block, own);
            slot.theirs = Some((own.cloned(), value.clone()));
            if unapplied && differs && changed {
                continue;
            }
            slot.settle();
            if differs && !unapplied {
                taken.push(change(block, &slot.live, value));
            }
        }
        Ok(self.record(taken))
    }

    /// The conflicts not answered yet, in the order of the tool's blocks.
    pub fn conflicts(&self) -> Vec<Conflict> {
        let conflict = |(block, slot): (&Block, &Slot)| {
            let (_, theirs) = slot.theirs.as_ref()?;
            Some(Conflict {
                path: block.pointer().into(),
                mine: slot.live.clone(),
                theirs: theirs.clone(),
            })
        };
        self.pairs().filter_map(conflict).collect()
    }

    /// Answers the conflict at `path`: the live value stays, as an edit of theirs still to apply.
    pub fn keep_mine(&mut self, path: &str) {
        for (block, slot) in self.tool.blocks.iter().zip(&mut self.slots) {
            if block.pointer() == path {
                slot.settle();
            }
        }
    }

    /// Answers the conflict at `path` with the file's value, as one step, and gives the change that made.
    pub fn take_theirs(&mut self, path: &str) -> Vec<Edit> {
        let mut found = self.conflicts().into_iter();
        let Some(conflict) = found.find(|conflict| conflict.path == path) else {
            return Vec::new();
        };
        self.keep_mine(path);
        self.edit(path, conflict.theirs).into_iter().collect()
    }

    /// The text Apply writes: `text`, the file read again just now, with the unapplied edits in it. `config` is the
    /// running config, for parents the file lacks ([`splice`]). Once it is written, call [`History::applied`].
    ///
    /// Refused while a conflict waits, or when `text` has a change that [`History::read`] has not seen.
    pub fn apply_to(&self, text: &str, config: &Value) -> Result<String, ApplyError> {
        if let Some(conflict) = self.conflicts().into_iter().next() {
            return Err(ApplyError::Conflict(conflict.path));
        }
        let file = serde_json::from_str::<Value>(text);
        let file = file.map_err(|e| SpliceError::NotJson(e.to_string()))?;
        for (block, slot) in self.pairs() {
            if slot.changed(block, file.pointer(block.pointer())) {
                return Err(ApplyError::Changed(block.pointer().into()));
            }
        }
        Ok(splice(text, &self.unapplied(), config)?)
    }
}
