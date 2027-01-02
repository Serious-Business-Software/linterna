//! A presentation-only score. Section and cue keys are names and game event kinds respectively.
use crate::AudioError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Score {
    pub bpm: u16,
    pub beats_per_bar: u8,
    pub start: String,
    pub sections: BTreeMap<String, Section>,
    #[serde(default)]
    pub cues: BTreeMap<String, Cue>,
    /// Event whose integer value drives the mix from zero to one hundred.
    pub intensity: Option<String>,
    #[serde(default = "default_fade")]
    pub fade_seconds: f32,
}

fn default_fade() -> f32 {
    0.25
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub bars: u16,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub sound: String,
    /// Linear gains at minimum and maximum intensity.
    #[serde(default = "unity")]
    pub gain: [f32; 2],
}
fn unity() -> [f32; 2] {
    [1.; 2]
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Boundary {
    #[default]
    Beat,
    Bar,
    End,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub section: Option<String>,
    #[serde(default)]
    pub when: Boundary,
    pub bridge: Option<String>,
    pub stinger: Option<String>,
}

impl Score {
    pub(crate) fn validate(&self, known: impl Fn(&str) -> bool) -> Result<(), AudioError> {
        if self.bpm == 0
            || self.beats_per_bar == 0
            || !self.fade_seconds.is_finite()
            || self.fade_seconds < 0.
        {
            return Err(AudioError::Config(
                "score needs positive tempo and meter and nonnegative fade".into(),
            ));
        }
        let section = |name: &str| {
            if !self.sections.contains_key(name) {
                return Err(AudioError::Config(format!("unknown score section {name}")));
            }
            Ok(())
        };
        let sound = |name: &str| {
            if known(name) {
                Ok(())
            } else {
                Err(AudioError::UnknownSound(name.into()))
            }
        };
        section(&self.start)?;
        for (name, s) in &self.sections {
            if name.trim().is_empty() || s.bars == 0 || !(1..=32).contains(&s.layers.len()) {
                return Err(AudioError::Config(format!("invalid score section {name}")));
            }
            for layer in &s.layers {
                sound(&layer.sound)?;
                if layer.gain.iter().any(|g| !(0.0..=1.0).contains(g)) {
                    return Err(AudioError::Config(format!("invalid gain in {name}")));
                }
            }
        }
        for (name, cue) in &self.cues {
            if let Some(target) = &cue.section {
                section(target)?;
                if let Some(bridge) = &cue.bridge {
                    section(bridge)?;
                }
            } else if cue.bridge.is_some() || cue.stinger.is_none() {
                return Err(AudioError::Config(format!(
                    "missing section for cue {name}"
                )));
            }
            if let Some(hit) = &cue.stinger {
                sound(hit)?;
            }
        }
        Ok(())
    }
}
