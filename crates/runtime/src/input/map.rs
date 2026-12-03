use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

pub use crate::bindings::BindingsError;

use super::{KeyCode, MouseButton, PadAxis, PadButton};

pub type ActionName = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisSlot {
    X,
    Y,
}

/// Stable game ABI targets. A button index is in `0..16`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RecordedControl {
    Button(u8),
    Axis(AxisSlot),
    Aim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DigitalSource {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(PadButton),
    Tap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AxisSource {
    Pad(PadAxis),
    DragX,
    DragY,
    Pinch,
}

/// A pair of pad axes from one stick. Mouse aiming stays in the recorded mouse position: the game knows where
/// its player is and derives the direction itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AimSource {
    Pad([PadAxis; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedAxis {
    pub source: AxisSource,
    pub inverted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Binding {
    Button(Vec<DigitalSource>),
    Axis {
        negative: Vec<DigitalSource>,
        positive: Vec<DigitalSource>,
        analog: Vec<SignedAxis>,
    },
    Aim(Vec<AimSource>),
}

pub type PlayerBindings = BTreeMap<ActionName, Binding>;

/// One manifest per game, keyed in settings by `Game::NAME`.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionManifest {
    pub targets: BTreeMap<ActionName, RecordedControl>,
    pub defaults: [PlayerBindings; 4],
    pub stick_deadzone: f32,
}

impl Default for ActionManifest {
    fn default() -> Self {
        Self {
            targets: BTreeMap::new(),
            defaults: Default::default(),
            stick_deadzone: 0.25,
        }
    }
}

/// Per-game settings. An empty binding explicitly unbinds the action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindingProfile {
    pub version: u32,
    pub overrides: [PlayerBindings; 4],
}

/// Validated targets and effective bindings for each populated entry.
#[derive(Clone, Debug)]
pub struct ActionMap {
    targets: BTreeMap<ActionName, RecordedControl>,
    players: [PlayerBindings; 4],
    deadzone: f32,
}

impl ActionMap {
    pub fn from_profile(
        manifest: &ActionManifest,
        overrides: &[PlayerBindings; 4],
    ) -> Result<Self, BindingsError> {
        let deadzone = manifest.stick_deadzone;
        if !(0.0..1.0).contains(&deadzone) {
            return Err(BindingsError::InvalidDeadzone(deadzone));
        }
        let mut targets = HashSet::new();
        for (name, &target) in &manifest.targets {
            if matches!(target, RecordedControl::Button(bit) if bit >= 16) {
                return Err(BindingsError::Parse(format!(
                    "{name}: button index must be below 16"
                )));
            }
            if !targets.insert(target) {
                return Err(BindingsError::Parse(format!("{name}: duplicate target")));
            }
        }
        let mut players = manifest.defaults.clone();
        for (player, (base, replacements)) in players.iter_mut().zip(overrides).enumerate() {
            for (name, binding) in base.iter().chain(replacements) {
                let Some(target) = manifest.targets.get(name) else {
                    return Err(BindingsError::Parse(format!(
                        "player {player}: unknown action {name}"
                    )));
                };
                if !binding_matches(*target, binding) {
                    return Err(BindingsError::Parse(format!(
                        "player {player} action {name}: invalid sources"
                    )));
                }
            }
            base.extend(replacements.clone());
        }
        Ok(Self {
            targets: manifest.targets.clone(),
            players,
            deadzone,
        })
    }

    pub fn bindings(
        &self,
        player: usize,
    ) -> impl Iterator<Item = (RecordedControl, &Binding)> + '_ {
        self.players
            .get(player)
            .into_iter()
            .flatten()
            .map(|(name, binding)| (self.targets[name], binding))
    }

    pub fn binding(&self, player: usize, name: &str) -> Option<&Binding> {
        self.players.get(player)?.get(name)
    }

    pub fn deadzone(&self) -> f32 {
        self.deadzone
    }
}

fn binding_matches(target: RecordedControl, binding: &Binding) -> bool {
    match (target, binding) {
        (RecordedControl::Button(_), Binding::Button(_))
        | (RecordedControl::Axis(_), Binding::Axis { .. }) => true,
        (RecordedControl::Aim, Binding::Aim(sources)) => sources.iter().all(|source| {
            matches!(
                source,
                AimSource::Pad([PadAxis::LeftX, PadAxis::LeftY])
                    | AimSource::Pad([PadAxis::RightX, PadAxis::RightY])
            )
        }),
        _ => false,
    }
}
