//! A game's registered shaders: each checked once when the set is made, then replaced or reverted only between
//! frames by hot reload (render contract, Fixed rules 13 and 15). Nothing here fails: a shader that does not pass
//! its checks is recorded as fallen back, and the engine draws its fallback.

use super::{CheckedShader, ShaderError, ShaderErrorKind, check};
use game::render::{ShaderKind, ShaderSource};
use std::collections::BTreeMap;

/// The most shaders a game may register; any after these fall back.
pub const MAX_SHADERS: usize = 64;

/// Where one shader stands. `Pending` belongs to the composer: a pipeline whose error scope has not resolved yet,
/// on the web, draws the fallback until it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShaderState {
    Ready,
    Pending,
    FellBack(ShaderError),
}

#[derive(Clone, Debug)]
struct Entry {
    kind: ShaderKind,
    /// The order the name was first registered in.
    index: usize,
    embedded: Result<CheckedShader, ShaderError>,
    active: Result<CheckedShader, ShaderError>,
}

#[derive(Clone, Debug, Default)]
pub struct ShaderSet {
    entries: BTreeMap<String, Entry>,
    generation: u64,
}

fn over_limit(name: &str) -> ShaderError {
    let message = format!("more than {MAX_SHADERS} shaders are registered");
    ShaderError::new(name, ShaderErrorKind::Rules, None, message)
}

impl ShaderSet {
    /// Checks every source. A repeated name replaces the earlier source in place.
    pub fn new(sources: &[ShaderSource]) -> ShaderSet {
        let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
        for s in sources {
            let index = entries.get(s.name).map_or(entries.len(), |e| e.index);
            let embedded = if index < MAX_SHADERS {
                check(s.kind, s.name, s.wgsl)
            } else {
                Err(over_limit(s.name))
            };
            let active = embedded.clone();
            let entry = Entry {
                kind: s.kind,
                index,
                embedded,
                active,
            };
            entries.insert(s.name.to_string(), entry);
        }
        ShaderSet {
            entries,
            generation: 0,
        }
    }

    /// Replaces every registered source, discarding any hot reloads. Advances the generation so
    /// a composer using this set rebuilds its pipelines, even when names are reused.
    pub fn replace_sources(&mut self, sources: &[ShaderSource]) {
        *self = Self {
            generation: self.generation.wrapping_add(1),
            ..Self::new(sources)
        };
    }

    /// Replaces a registered shader's source when the new one passes `check`; on an error the previous version
    /// keeps running and nothing changes.
    pub fn replace(&mut self, name: &str, wgsl: String) -> Result<(), ShaderError> {
        let Some(entry) = self.entries.get_mut(name) else {
            let message = format!("no shader named `{name}` is registered");
            return Err(ShaderError::new(
                name,
                ShaderErrorKind::Unknown,
                None,
                message,
            ));
        };
        if entry.index >= MAX_SHADERS {
            return Err(over_limit(name));
        }
        entry.active = Ok(check(entry.kind, name, &wgsl)?);
        self.generation += 1;
        Ok(())
    }

    /// Goes back to the embedded source. An unknown name changes nothing.
    pub fn revert(&mut self, name: &str) {
        if let Some(entry) = self.entries.get_mut(name) {
            entry.active = entry.embedded.clone();
            self.generation += 1;
        }
    }

    /// Every registered shader, sorted by name.
    pub fn status(&self) -> Vec<(String, ShaderState)> {
        let state = |e: &Entry| match &e.active {
            Ok(_) => ShaderState::Ready,
            Err(err) => ShaderState::FellBack(err.clone()),
        };
        self.entries
            .iter()
            .map(|(name, e)| (name.clone(), state(e)))
            .collect()
    }

    /// Bumps on every successful replace and every revert, so a composer knows to rebuild pipelines.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The checked shader the engine draws with now, or `None` when it fell back or is not registered.
    pub fn shader(&self, name: &str) -> Option<&CheckedShader> {
        self.entries.get(name)?.active.as_ref().ok()
    }
}
