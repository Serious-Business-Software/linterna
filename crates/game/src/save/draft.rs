//! A save made in parts, for a host that cannot stop for the whole of it.

use super::{SaveError, SaveFile, SaveGame, seal};
use crate::StateHasher;
use crate::prelude::*;
use crate::session::Session;
use serde::Deserialize;

/// A save of a session as it was when the draft was made, while the session plays on. Each [`Draft::go_on`] does about
/// a fourth of the work, and the last gives the document, which [`SaveFile::from_json`] reads like any other. As
/// [`SaveFile::of`] does, it refuses a state that would not load.
///
/// The state is written and read as text only, without a [`serde_json::Value`] in between, which takes a small processor
/// several times as long. Its fields are therefore in their own order in the document and not in that of the alphabet.
pub struct Draft<G: SaveGame> {
    file: SaveFile<G::State>,
    text: String,
    next: Part,
}

enum Part {
    Write,
    Read,
    Compare,
    Seal,
}

/// Only the state of a document.
#[derive(Deserialize)]
struct Back<S> {
    state: S,
}

impl<G: SaveGame> Draft<G> {
    /// Copies the state, and nothing more.
    pub fn new(session: &Session<G>, saved_at_ms: u64) -> Draft<G> {
        Draft {
            file: SaveFile::around(session, saved_at_ms, session.state().clone()),
            text: String::new(),
            next: Part::Write,
        }
    }

    /// Bytes of the document so far, to judge how long the next part takes. 0 before the first.
    pub fn size(&self) -> usize {
        self.text.len()
    }

    /// Does the next part, and gives the document after the last one.
    pub fn go_on(&mut self) -> Result<Option<String>, SaveError> {
        let write = |file: &SaveFile<G::State>| {
            serde_json::to_string(file).map_err(|e| SaveError::Unsaveable(e.to_string()))
        };
        self.next = match self.next {
            Part::Write => {
                G::prepare();
                self.text = write(&self.file)?;
                Part::Read
            }
            Part::Read => {
                let back: Back<G::State> = serde_json::from_str(&self.text)
                    .map_err(|e| SaveError::Unsaveable(format!("it does not read back: {e}")))?;
                self.file.state = back.state;
                Part::Compare
            }
            Part::Compare => {
                let mut hash = StateHasher::new();
                G::hash(&self.file.state, &mut hash);
                if hash.finish().to_hex() != self.file.hash || write(&self.file)? != self.text {
                    return Err(SaveError::Unsaveable(
                        "it reads back different (a skipped or lossy field?)".into(),
                    ));
                }
                Part::Seal
            }
            Part::Seal => return Ok(Some(seal(&self.text))),
        };
        Ok(None)
    }
}
