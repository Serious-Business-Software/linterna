//! Rule 26: one serialized shape for agents and saves. Entries name their animation, skins and slots go by name,
//! `Fx` values are raw integers, and `bones` holds the pose at `now` for agents and replay queries; reading skips
//! `bones` and resolves the skeleton through the registry.

use crate::data::SkeletonData;
use crate::registry::lookup;
use crate::skeleton::Skeleton;
use crate::state::{AnimState, Blend, Entry, MAX_TRACKS, Track};
use fixed::{Fx, Vec2Fx};
use serde::de::{Error, IgnoredAny};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryShape {
    animation: String,
    start: u32,
    speed: i32,
    looping: bool,
    weight: i32,
    blend: String,
    mix_ticks: u32,
    delay: u32,
    queued_at: u32,
    start_events_owed: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackShape {
    current: Option<EntryShape>,
    previous: Option<EntryShape>,
    queue: Vec<EntryShape>,
    mix_start: u32,
    mix_ticks: u32,
}

#[derive(Serialize)]
struct BoneShape {
    x: i32,
    y: i32,
    rotation: i32,
    scale_x: i32,
    scale_y: i32,
}

/// The shape, with `bones` a map when written and ignored when read.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Shape<B> {
    skeleton: String,
    fingerprint: u64,
    instance: u32,
    tick_rate: u32,
    skins: Vec<String>,
    tracks: Vec<TrackShape>,
    now: u32,
    ik_targets: Vec<Option<[i32; 2]>>,
    overrides: Vec<(String, Option<String>)>,
    flip_x: bool,
    flip_y: bool,
    #[serde(default)]
    bones: B,
}

fn entry_out(data: &SkeletonData, e: &Entry) -> EntryShape {
    let name = data.animations.get(e.animation.index());
    EntryShape {
        animation: name.map(|a| a.name.clone()).unwrap_or_default(),
        start: e.start,
        speed: e.speed.raw(),
        looping: e.looping,
        weight: e.weight.raw(),
        blend: if e.blend == Blend::Add {
            "add"
        } else {
            "replace"
        }
        .to_string(),
        mix_ticks: e.mix_ticks,
        delay: e.delay,
        queued_at: e.queued_at,
        start_events_owed: e.start_events_owed,
    }
}

impl Serialize for Skeleton {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let data = self.data.data();
        let pose = self.pose();
        let bones = data.bones.iter().zip(&pose.bones).map(|(bone, m)| {
            let scale = m.scale();
            let shape = BoneShape {
                x: m.tx.raw(),
                y: m.ty.raw(),
                rotation: m.rotation().to_degrees_fx().raw(),
                scale_x: scale.x.raw(),
                scale_y: scale.y.raw(),
            };
            (bone.name.clone(), shape)
        });
        let track = |t: &Track| TrackShape {
            current: t.current.as_ref().map(|e| entry_out(data, e)),
            previous: t.previous.as_ref().map(|e| entry_out(data, e)),
            queue: t.queue.iter().map(|e| entry_out(data, e)).collect(),
            mix_start: t.mix_start,
            mix_ticks: t.mix_ticks,
        };
        let shape = Shape {
            skeleton: data.name.clone(),
            fingerprint: data.fingerprint,
            instance: self.instance,
            tick_rate: self.tick_rate,
            skins: self
                .skins
                .iter()
                .map(|k| data.skins[k.index()].name.clone())
                .collect(),
            tracks: self.anim.tracks.iter().map(track).collect(),
            now: self.anim.now,
            ik_targets: self
                .ik_targets
                .iter()
                .map(|t| t.map(|p| [p.x.raw(), p.y.raw()]))
                .collect(),
            overrides: (self.slot_overrides.iter())
                .map(|(slot, name)| (data.slots[slot.index()].name.clone(), name.clone()))
                .collect(),
            flip_x: self.flip_x,
            flip_y: self.flip_y,
            bones: bones.collect::<BTreeMap<_, _>>(),
        };
        shape.serialize(s)
    }
}

fn entry_in(data: &SkeletonData, e: EntryShape) -> Result<Entry, String> {
    let animation = data
        .animation(&e.animation)
        .ok_or_else(|| format!("no animation {:?}", e.animation))?;
    let blend = match e.blend.as_str() {
        "replace" => Blend::Replace,
        "add" => Blend::Add,
        other => return Err(format!("no blend mode {other:?}")),
    };
    Ok(Entry {
        animation,
        start: e.start,
        speed: Fx(e.speed.max(0)),
        looping: e.looping,
        weight: Fx(e.weight.clamp(0, Fx::ONE.raw())),
        blend,
        mix_ticks: e.mix_ticks,
        delay: e.delay,
        queued_at: e.queued_at,
        start_events_owed: e.start_events_owed,
    })
}

fn track_in(data: &SkeletonData, t: TrackShape) -> Result<Track, String> {
    let entry = |e: Option<EntryShape>| e.map(|e| entry_in(data, e)).transpose();
    Ok(Track {
        current: entry(t.current)?,
        previous: entry(t.previous)?,
        queue: t
            .queue
            .into_iter()
            .map(|e| entry_in(data, e))
            .collect::<Result<_, _>>()?,
        mix_start: t.mix_start,
        mix_ticks: t.mix_ticks,
    })
}

fn skeleton_in(shape: Shape<Option<IgnoredAny>>) -> Result<Skeleton, String> {
    let id = lookup(&shape.skeleton, shape.fingerprint).map_err(|e| e.to_string())?;
    let data = id.data();
    let named = |what: &str, name: &str| format!("skeleton {:?}: no {what} {name:?}", data.name);
    let skins = (shape.skins.iter())
        .map(|n| data.skin(n).ok_or_else(|| named("skin", n)))
        .collect::<Result<_, _>>()?;
    if shape.tracks.len() > MAX_TRACKS {
        return Err(format!(
            "{} tracks; at most {MAX_TRACKS}",
            shape.tracks.len()
        ));
    }
    let tracks = (shape.tracks.into_iter())
        .map(|t| track_in(data, t).map_err(|e| format!("skeleton {:?}: {e}", data.name)))
        .collect::<Result<_, _>>()?;
    if shape.ik_targets.len() != data.ik.len() {
        let n = shape.ik_targets.len();
        return Err(format!(
            "{n} IK targets; skeleton {:?} has {}",
            data.name,
            data.ik.len()
        ));
    }
    let point = |p: [i32; 2]| Vec2Fx::new(Fx(p[0]), Fx(p[1]));
    let slot_overrides: Vec<_> = (shape.overrides.into_iter())
        .map(|(slot, name)| Ok((data.slot(&slot).ok_or_else(|| named("slot", &slot))?, name)))
        .collect::<Result<_, String>>()?;
    for (i, (slot, _)) in slot_overrides.iter().enumerate() {
        if slot_overrides[..i].iter().any(|(s, _)| s == slot) {
            let name = &data.slots[slot.index()].name;
            return Err(format!(
                "skeleton {:?}: slot {name:?} is overridden twice",
                data.name
            ));
        }
    }
    Ok(Skeleton {
        data: id,
        instance: shape.instance,
        skins,
        anim: AnimState {
            now: shape.now,
            tracks,
        },
        ik_targets: shape.ik_targets.into_iter().map(|t| t.map(point)).collect(),
        slot_overrides,
        flip_x: shape.flip_x,
        flip_y: shape.flip_y,
        tick_rate: shape.tick_rate,
    })
}

impl<'de> Deserialize<'de> for Skeleton {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Skeleton, D::Error> {
        skeleton_in(Shape::deserialize(d)?).map_err(D::Error::custom)
    }
}
