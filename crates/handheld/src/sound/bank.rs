//! The sounds of a game and what its events do to them, read from the same `audio.json` as on a computer.

use super::{Bus, FULL, Mixer, Play, Wave};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Number;

/// What one kind of event does, in this order.
#[derive(Clone, Debug, Default)]
struct Cue {
    /// Sounds to stop.
    stops: Vec<usize>,
    stop_bus: Option<Bus>,
    music: Option<Play>,
    play: Option<Play>,
}

/// A game's sounds.
#[derive(Clone, Debug, Default)]
pub struct Bank {
    /// Of the master, the music and the effects.
    volumes: [u32; 3],
    music: Option<Play>,
    cues: BTreeMap<String, Cue>,
    bytes: usize,
    lacks: Vec<String>,
}

// What is only named here is known and not needed on a device; an unknown name is a mistake.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[allow(dead_code)]
struct Doc {
    volumes: Volumes,
    sounds: BTreeMap<String, String>,
    music: Option<Track>,
    events: BTreeMap<String, Sound>,
    music_events: BTreeMap<String, Track>,
    stop_events: BTreeMap<String, Stop>,
    stream: IgnoredAny,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Volumes {
    master: Option<Number>,
    music: Option<Number>,
    sfx: Option<Number>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Track {
    sound: String,
    volume: Option<Number>,
    fade: Option<Number>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stop {
    sound: Option<String>,
    bus: Option<Bus>,
    fade: Option<Number>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct Sound {
    sound: String,
    bus: Option<Bus>,
    volume: Option<Number>,
    #[serde(default)]
    pan_by_id: BTreeMap<String, IgnoredAny>,
    falloff: Option<IgnoredAny>,
    #[serde(default)]
    looping: bool,
    #[serde(default)]
    stop_on: BTreeSet<String>,
    caption: Option<IgnoredAny>,
    caption_key: Option<IgnoredAny>,
    announce: Option<IgnoredAny>,
}

impl Bank {
    /// Reads `audio.json` and its sounds. `files` has each path named there with the bytes of the file, built into the
    /// program with `include_bytes!`. What cannot be carried is left out and listed in [`Bank::lacks`]; what a computer
    /// would refuse too is an error.
    pub fn new(json: &str, files: &[(&str, &'static [u8])]) -> Result<Bank, String> {
        let doc: Doc = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut bank = Bank::default();
        let mut waves = Vec::new();
        for (name, path) in &doc.sounds {
            let file = files.iter().find(|(p, _)| p == path);
            let (_, file) = file.ok_or_else(|| format!("{name}: no file {path}"))?;
            waves.push(if file.starts_with(b"OggS") {
                bank.lacks
                    .push(format!("{name}: Ogg Vorbis is not carried, use WAV"));
                None
            } else {
                let wave = Wave::new(file).map_err(|why| format!("{name}: {why}"))?;
                bank.bytes += wave.bytes();
                Some(wave)
            });
        }
        let find = |name: &String, by: &str| {
            let at = doc.sounds.keys().position(|n| n == name);
            at.ok_or_else(|| format!("{by}: unknown sound {name:?}"))
        };
        let play = |name: &String, volume: &Option<Number>, by: &str| {
            let (sound, volume) = (find(name, by)?, level(volume, by)?);
            let (bus, looping) = (Bus::Music, true);
            #[rustfmt::skip]
            let play = |wave| Play { wave, sound, volume, bus, looping };
            Ok::<_, String>(waves[sound].map(play))
        };
        let volume = &doc.volumes;
        bank.volumes[0] = level(&volume.master, "volumes.master")?;
        bank.volumes[1] = level(&volume.music, "volumes.music")?;
        bank.volumes[2] = level(&volume.sfx, "volumes.sfx")?;
        if let Some(track) = &doc.music {
            bank.music = play(&track.sound, &track.volume, "music")?;
        }
        for (kind, event) in &doc.events {
            let started = play(&event.sound, &event.volume, kind)?;
            let bus = event.bus.unwrap_or(Bus::Sfx);
            let looping = event.looping;
            bank.cue(kind).play = started.map(|play| Play {
                bus,
                looping,
                ..play
            });
            let sound = find(&event.sound, kind)?;
            for stop in &event.stop_on {
                bank.cue(stop).stops.push(sound);
            }
            if event.falloff.is_some() {
                bank.lacks.push(format!(
                    "{kind}: falloff is not carried, it plays at full volume"
                ));
            }
            if !event.pan_by_id.is_empty() {
                bank.lacks.push(format!(
                    "{kind}: pan_by_id is not carried, it plays in the centre"
                ));
            }
        }
        for (kind, track) in &doc.music_events {
            bank.cue(kind).music = play(&track.sound, &track.volume, kind)?;
            bank.fade(kind, &track.fade);
        }
        for (kind, stop) in &doc.stop_events {
            match (&stop.sound, stop.bus) {
                (Some(sound), None) => {
                    let sound = find(sound, kind)?;
                    bank.cue(kind).stops.push(sound);
                }
                (None, Some(bus)) => bank.cue(kind).stop_bus = Some(bus),
                _ => return Err(format!("{kind}: a stop event names one of sound and bus")),
            }
            bank.fade(kind, &stop.fade);
        }
        Ok(bank)
    }

    /// What the file asks for and this mixer does not do, a line for each.
    pub fn lacks(&self) -> &[String] {
        &self.lacks
    }

    /// The bytes of all samples, which take that much of the program's memory.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// A mixer at the volumes of the file, with its music started.
    pub fn mixer(&self) -> Mixer {
        let mut mixer = Mixer::new(self.volumes);
        mixer.music(self.music);
        mixer
    }

    /// Does what an event of this kind asks for, in the order of a computer: stop, change the music, play.
    pub fn hear(&self, kind: &str, mixer: &mut Mixer) {
        let Some(cue) = self.cues.get(kind) else {
            return;
        };
        for sound in &cue.stops {
            mixer.stop(*sound);
        }
        if let Some(bus) = cue.stop_bus {
            mixer.stop_bus(bus);
        }
        if cue.music.is_some() {
            mixer.music(cue.music);
        }
        if let Some(play) = cue.play {
            if play.looping {
                // The event again starts it over.
                mixer.stop(play.sound);
            }
            mixer.play(play);
        }
    }

    fn cue(&mut self, kind: &str) -> &mut Cue {
        self.cues.entry(kind.into()).or_default()
    }

    fn fade(&mut self, kind: &str, fade: &Option<Number>) {
        if fade
            .as_ref()
            .is_some_and(|n| parts(n, 1_000_000) != Some(0))
        {
            let lack = format!("{kind}: a fade is not carried, it switches at once");
            self.lacks.push(lack);
        }
    }
}

/// A volume from 0 to 1 as a part of [`FULL`]; 1 where none is given.
fn level(volume: &Option<Number>, by: &str) -> Result<u32, String> {
    let Some(number) = volume else {
        return Ok(FULL);
    };
    let level = parts(number, FULL.into()).filter(|level| *level <= u64::from(FULL));
    let level = level.ok_or_else(|| format!("{by}: volume {number}"))?;
    Ok(level as u32)
}

/// `number * whole`, rounded, read from its digits; `None` below 0 and from a million up.
fn parts(number: &Number, whole: u64) -> Option<u64> {
    let text = number.to_string();
    let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
    let power: i32 = power.parse().ok()?;
    if power != 0 {
        // Only very small and very large numbers are written so.
        return (power < 0 && !text.starts_with('-')).then_some(0);
    }
    let (units, part) = digits.split_once('.').unwrap_or((digits, "0"));
    let units: u64 = units.parse().ok().filter(|units| *units < 1_000_000)?;
    let part = &part[..part.len().min(9)];
    let ten = 10u64.pow(part.len() as u32);
    let part: u64 = part.parse().ok()?;
    Some(units * whole + (part * whole + ten / 2) / ten)
}
