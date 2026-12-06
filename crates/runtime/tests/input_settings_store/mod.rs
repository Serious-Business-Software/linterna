//! In-memory profile storage and test-only import of the current settings tokens.

use runtime::bindings::{Action as Legacy, ActionMap as LegacyMap, InputSource};
use runtime::input::{
    ActionManifest, ActionMap, AxisSlot, AxisSource, Binding, BindingProfile, BindingsError,
    DigitalSource, LiveInput, PadAxis, PlayerBindings, RecordedControl,
};
use serde_json::{Value, json};

use crate::input_resolver::axis;

pub trait Profiles {
    fn bytes(&self) -> &[u8];
    fn fail_writes(&mut self, fail: bool);
    fn load(&mut self, game: &str, manifest: &ActionManifest) -> Vec<String>;
    fn edit(
        &mut self,
        game: &str,
        manifest: &ActionManifest,
        slot: usize,
        name: &str,
        binding: Option<Binding>,
    ) -> Result<(), String>;
    fn apply(&mut self, live: &mut LiveInput) -> bool;
}

pub struct MemoryProfiles {
    bytes: Vec<u8>,
    fail_writes: bool,
    pending: Option<ActionMap>,
}

impl Default for MemoryProfiles {
    fn default() -> Self {
        Self::from_bytes(b"{}".to_vec())
    }
}

impl MemoryProfiles {
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            fail_writes: false,
            pending: None,
        }
    }

    fn document(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap_or(Value::Null)
    }
}

fn decode(
    document: &Value,
    game: &str,
    manifest: &ActionManifest,
) -> ([PlayerBindings; 4], Vec<String>) {
    let mut overrides: [PlayerBindings; 4] = Default::default();
    let mut diagnostics = Vec::new();
    let Some(profile) = document.get(game) else {
        if !document.is_object() {
            diagnostics.push("document".into());
        }
        return (overrides, diagnostics);
    };
    let slots = profile.get("overrides").and_then(Value::as_array);
    let Some(slots) =
        slots.filter(|slots| slots.len() == overrides.len() && profile["version"] == 1)
    else {
        diagnostics.push("profile".into());
        return (overrides, diagnostics);
    };
    for (slot, raw) in slots.iter().enumerate() {
        let Some(entries) = raw.as_object() else {
            diagnostics.push(format!("{slot}"));
            continue;
        };
        for (name, raw) in entries {
            if let Ok(binding) = serde_json::from_value::<Binding>(raw.clone()) {
                overrides[slot].insert(name.clone(), binding);
                if ActionMap::from_profile(manifest, &overrides).is_ok() {
                    continue;
                }
                overrides[slot].remove(name);
            }
            diagnostics.push(format!("{slot}/{name}"));
        }
    }
    (overrides, diagnostics)
}

impl Profiles for MemoryProfiles {
    fn fail_writes(&mut self, fail: bool) {
        self.fail_writes = fail;
    }

    fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn load(&mut self, game: &str, manifest: &ActionManifest) -> Vec<String> {
        let (overrides, diagnostics) = decode(&self.document(), game, manifest);
        self.pending = Some(ActionMap::from_profile(manifest, &overrides).unwrap());
        diagnostics
    }

    fn edit(
        &mut self,
        game: &str,
        manifest: &ActionManifest,
        slot: usize,
        name: &str,
        binding: Option<Binding>,
    ) -> Result<(), String> {
        let mut document = self.document();
        let (mut overrides, _) = decode(&document, game, manifest);
        let map = overrides
            .get_mut(slot)
            .ok_or_else(|| format!("invalid slot {slot}"))?;
        match binding {
            Some(binding) => {
                map.insert(name.to_owned(), binding);
            }
            None => {
                map.remove(name);
            }
        }
        let map = ActionMap::from_profile(manifest, &overrides).map_err(|err| err.to_string())?;
        if !document.is_object() {
            document = json!({});
        }
        document[game] = serde_json::to_value(BindingProfile {
            version: 1,
            overrides,
        })
        .unwrap();
        if self.fail_writes {
            return Err("write failed".into());
        }
        self.bytes = serde_json::to_vec(&document).unwrap();
        self.pending = Some(map);
        Ok(())
    }

    fn apply(&mut self, live: &mut LiveInput) -> bool {
        if let Some(map) = self.pending.take() {
            live.set_map(map);
            true
        } else {
            false
        }
    }
}

fn digital(legacy: &LegacyMap, slot: usize, action: Legacy) -> Vec<DigitalSource> {
    legacy
        .sources(slot, action)
        .iter()
        .map(|source| match source {
            InputSource::Key(key) => {
                DigitalSource::Key(serde_json::from_value(json!(format!("{key:?}"))).unwrap())
            }
            InputSource::Mouse(button) => DigitalSource::Mouse(*button),
            InputSource::Pad(button) => DigitalSource::Pad(*button),
        })
        .collect()
}

pub fn import_legacy(legacy: &LegacyMap) -> Result<ActionMap, BindingsError> {
    let buttons = [
        ("action", Legacy::Action),
        ("start", Legacy::Start),
        ("back", Legacy::Back),
        ("secondary", Legacy::Secondary),
        ("run", Legacy::Run),
        ("interact", Legacy::Interact),
    ];
    let axes = [
        (
            "move_x",
            AxisSlot::X,
            Legacy::MoveLeft,
            Legacy::MoveRight,
            PadAxis::LeftX,
        ),
        (
            "move_y",
            AxisSlot::Y,
            Legacy::MoveDown,
            Legacy::MoveUp,
            PadAxis::LeftY,
        ),
    ];
    let manifest = ActionManifest {
        targets: buttons
            .iter()
            .enumerate()
            .map(|(i, (name, _))| ((*name).into(), RecordedControl::Button(i as u8)))
            .chain(
                axes.iter()
                    .map(|(name, slot, ..)| ((*name).into(), RecordedControl::Axis(*slot))),
            )
            .collect(),
        defaults: std::array::from_fn(|slot| {
            buttons
                .iter()
                .map(|&(name, action)| {
                    (name.into(), Binding::Button(digital(legacy, slot, action)))
                })
                .chain(axes.iter().map(|&(name, _, negative, positive, stick)| {
                    (
                        name.into(),
                        axis(
                            digital(legacy, slot, negative),
                            digital(legacy, slot, positive),
                            vec![AxisSource::Pad(stick)],
                        ),
                    )
                }))
                .collect()
        }),
        stick_deadzone: legacy.deadzone(),
    };
    ActionMap::from_profile(&manifest, &Default::default())
}
