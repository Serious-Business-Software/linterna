//! The whole controls settings document: one versioned profile per game, decoded entry by entry.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::Value;

use super::{
    ActionManifest, ActionMap, Binding, BindingProfile, BindingsError, PROFILE_VERSION,
    PlayerBindings,
};

/// One saved thing that was skipped, so whatever it covered falls back to its defaults.
/// Rendering it names the narrowest damaged scope: `document`, `game`, `game/player` or
/// `game/player/action`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Diagnostic {
    /// The text was not a settings object at all.
    Document,
    /// One game's profile had another version or a shape this build cannot read.
    Profile(String),
    /// One player's override map was not an object.
    Player { game: String, player: usize },
    /// One action entry was unreadable or invalid for its target.
    Entry {
        game: String,
        player: usize,
        action: String,
    },
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document => f.write_str("document"),
            Self::Profile(game) => f.write_str(game),
            Self::Player { game, player } => write!(f, "{game}/{player}"),
            Self::Entry {
                game,
                player,
                action,
            } => write!(f, "{game}/{player}/{action}"),
        }
    }
}

/// Every saved controls profile, keyed by `Game::NAME`. Damage is reported, never fatal: the
/// affected entries are skipped so the rest of the document and every other game still load.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlsSettings {
    profiles: BTreeMap<String, BindingProfile>,
}

impl ControlsSettings {
    pub fn profile(&self, game: &str) -> Option<&BindingProfile> {
        self.profiles.get(game)
    }

    pub fn is_empty(&self) -> bool {
        self.profiles.is_empty()
    }

    /// Stores one game's profile, always at [`PROFILE_VERSION`]: a saved profile is written at the
    /// version this build reads and no other.
    pub fn insert(&mut self, game: &str, mut profile: BindingProfile) {
        profile.version = PROFILE_VERSION;
        self.profiles.insert(game.to_owned(), profile);
    }

    /// Serializes the whole document as compact JSON with games in name order.
    pub fn encode(&self) -> String {
        serde_json::to_string(&self.profiles).expect("controls settings always serialize")
    }

    /// Reads a whole document, decoding each game and each entry on its own so one damaged entry
    /// never hides a good one elsewhere.
    pub fn decode(text: &str) -> (Self, Vec<Diagnostic>) {
        let mut settings = Self::default();
        let mut diagnostics = Vec::new();
        let Ok(Value::Object(games)) = serde_json::from_str::<Value>(text) else {
            diagnostics.push(Diagnostic::Document);
            return (settings, diagnostics);
        };
        for (game, raw) in games {
            match read_profile(&game, &raw) {
                Ok((profile, skipped)) => {
                    settings.profiles.insert(game, profile);
                    diagnostics.extend(skipped);
                }
                Err(diagnostic) => diagnostics.push(diagnostic),
            }
        }
        (settings, diagnostics)
    }

    /// Replaces (`Some`) or clears (`None`) one action's saved override. The whole candidate is
    /// validated first, so a rejected edit leaves the document exactly as it was, and a game saved
    /// with no overrides left is dropped so the document only holds what differs from the defaults.
    pub fn edit(
        &mut self,
        game: &str,
        manifest: &ActionManifest,
        player: usize,
        action: &str,
        binding: Option<Binding>,
    ) -> Result<(), BindingsError> {
        self.change(game, manifest, player, |overrides| match binding {
            Some(binding) => {
                overrides[player].insert(action.to_owned(), binding);
            }
            None => {
                overrides[player].remove(action);
            }
        })
    }

    /// Removes every saved override for one player, so that player uses the manifest defaults.
    pub fn reset(
        &mut self,
        game: &str,
        manifest: &ActionManifest,
        player: usize,
    ) -> Result<(), BindingsError> {
        self.change(game, manifest, player, |overrides| {
            overrides[player].clear();
        })
    }

    fn change(
        &mut self,
        game: &str,
        manifest: &ActionManifest,
        player: usize,
        apply: impl FnOnce(&mut [PlayerBindings; 4]),
    ) -> Result<(), BindingsError> {
        if player >= 4 {
            return Err(BindingsError::InvalidPlayer { player });
        }
        let (mut overrides, _) = self.overrides(game, manifest);
        apply(&mut overrides);
        ActionMap::from_profile(manifest, &overrides)?;
        if overrides.iter().all(PlayerBindings::is_empty) {
            self.profiles.remove(game);
        } else {
            self.insert(
                game,
                BindingProfile {
                    version: PROFILE_VERSION,
                    overrides,
                },
            );
        }
        Ok(())
    }

    /// The effective overrides for one game: every saved entry that validates against `manifest`,
    /// with a diagnostic for each entry that had to be skipped.
    pub fn overrides(
        &self,
        game: &str,
        manifest: &ActionManifest,
    ) -> ([PlayerBindings; 4], Vec<Diagnostic>) {
        let mut effective: [PlayerBindings; 4] = Default::default();
        let mut diagnostics = Vec::new();
        let Some(profile) = self.profiles.get(game) else {
            return (effective, diagnostics);
        };
        for (player, saved) in profile.overrides.iter().enumerate() {
            for (action, binding) in saved {
                effective[player].insert(action.clone(), binding.clone());
                if ActionMap::from_profile(manifest, &effective).is_ok() {
                    continue;
                }
                effective[player].remove(action);
                diagnostics.push(Diagnostic::Entry {
                    game: game.to_owned(),
                    player,
                    action: action.clone(),
                });
            }
        }
        (effective, diagnostics)
    }
}

/// Reads one game's profile, skipping entries whose binding text this build cannot read.
fn read_profile(game: &str, raw: &Value) -> Result<(BindingProfile, Vec<Diagnostic>), Diagnostic> {
    let damaged = || Diagnostic::Profile(game.to_owned());
    let fields = raw.as_object().ok_or_else(damaged)?;
    let known = |field: &str| matches!(field, "version" | "overrides");
    if !fields.keys().all(|field| known(field)) {
        return Err(damaged());
    }
    let version = fields.get("version").and_then(Value::as_u64);
    if version != Some(u64::from(PROFILE_VERSION)) {
        return Err(damaged());
    }
    let slots = fields
        .get("overrides")
        .and_then(Value::as_array)
        .filter(|slots| slots.len() == 4)
        .ok_or_else(damaged)?;
    let mut overrides: [PlayerBindings; 4] = Default::default();
    let mut diagnostics = Vec::new();
    for (player, raw) in slots.iter().enumerate() {
        let Some(entries) = raw.as_object() else {
            diagnostics.push(Diagnostic::Player {
                game: game.to_owned(),
                player,
            });
            continue;
        };
        for (action, raw) in entries {
            match serde_json::from_value::<Binding>(raw.clone()) {
                Ok(binding) => {
                    overrides[player].insert(action.clone(), binding);
                }
                Err(_) => diagnostics.push(Diagnostic::Entry {
                    game: game.to_owned(),
                    player,
                    action: action.clone(),
                }),
            }
        }
    }
    Ok((
        BindingProfile {
            version: PROFILE_VERSION,
            overrides,
        },
        diagnostics,
    ))
}
