//! The pose goldens (contract, rule 30): every fixture runs one fixed script, and every tenth tick the pose (bone
//! affines, geometry with its uvs and triangles, the saturation count and the events fired since the last sample) is hashed. The expected hashes are data in
//! `conformance/data/goldens.json`, so a platform that evaluates differently fails here. The importers' fixtures
//! use the same script.

use crate::hash::{write_len, write_str};
use crate::skeleton::{FiredEvent, Skeleton, SkeletonId};
use crate::state::{Blend, TrackPlay};
use fixed::{Fx, Vec2Fx};
use game::StateHasher;
use std::collections::BTreeMap;

/// Ticks between samples.
pub const EVERY: u32 = 10;
/// Ticks each animation plays before the next is set.
pub const SPAN: u32 = 40;

/// The committed hashes for `fixture`, or `None` if it has none.
pub fn expected(fixture: &str) -> Option<Vec<String>> {
    let all: BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("data/goldens.json")).ok()?;
    all.get(fixture).cloned()
}

fn write_pose(sk: &Skeleton, fired: &[FiredEvent], h: &mut StateHasher) {
    let pose = sk.pose();
    write_len(h, pose.bones.len());
    for m in &pose.bones {
        for v in [m.a, m.b, m.c, m.d, m.tx, m.ty] {
            h.write_fx(v);
        }
    }
    let geometry = pose.geometry(sk);
    write_len(h, geometry.items.len());
    for item in &geometry.items {
        h.write_u32(u32::from(item.slot) << 16 | u32::from(item.frame));
        h.write_u32(u32::from_le_bytes([
            item.color.r,
            item.color.g,
            item.color.b,
            item.color.a,
        ]));
        write_len(h, item.points.len());
        for p in &item.points {
            h.write_fx(p.x);
            h.write_fx(p.y);
        }
        write_len(h, item.uvs.len());
        item.uvs
            .iter()
            .for_each(|[u, v]| h.write_u32(u32::from(*u) << 16 | u32::from(*v)));
        write_len(h, item.triangles.len());
        for t in &item.triangles {
            t.iter().for_each(|i| h.write_u32(u32::from(*i)));
        }
    }
    h.write_u32(pose.saturations);
    write_len(h, fired.len());
    for e in fired {
        write_str(h, e.name);
        for v in [u32::from(e.track), e.tick, e.time_us] {
            h.write_u32(v);
        }
        h.write_i32(e.values.int);
        write_str(h, e.values.string.as_deref().unwrap_or(""));
    }
}

/// Runs the script on `id` and returns the hash at every sample. Each animation, in data order, is set on track 0
/// for [`SPAN`] ticks (looping, mixing over 10 ticks after the first); from tick 20 the first animation also plays
/// on track 1 as a half-weight `Add` layer; at tick 50 every IK constraint's target moves to (1.5, 0.5) and at 65 it
/// follows its bone again; at tick 60 the last skin is set; from tick 70 the pose is flipped in x, and from 75 in y. The run lasts one span past the last animation, and at least 80 ticks.
pub fn run(id: SkeletonId) -> Vec<String> {
    let data = id.data();
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let names: Vec<&str> = data.animations.iter().map(|a| a.name.as_str()).collect();
    let end = (SPAN * (names.len() as u32 + 1)).max(80);
    let (mut fired, mut out) = (Vec::new(), Vec::new());
    for tick in 0..=end {
        if tick % SPAN == 0
            && let Some(a) = names
                .get((tick / SPAN) as usize)
                .and_then(|n| data.animation(n))
        {
            let mix_ticks = if tick == 0 { 0 } else { 10 };
            sk.set(
                0,
                a,
                TrackPlay {
                    looping: true,
                    mix_ticks,
                    ..TrackPlay::default()
                },
            );
        }
        if let (20, Some(a)) = (tick, names.first().and_then(|n| data.animation(n))) {
            let layer = TrackPlay {
                looping: true,
                blend: Blend::Add,
                weight: Fx(32768),
                ..TrackPlay::default()
            };
            sk.set(1, a, layer);
        }
        if tick == 50 {
            for ik in &data.ik {
                if let Some(k) = data.ik_constraint(&ik.name) {
                    sk.set_ik_target(k, Some(Vec2Fx::new(Fx(98304), Fx(32768))));
                }
            }
        }
        if let (60, Some(skin)) = (tick, data.skins.last().and_then(|s| data.skin(&s.name))) {
            sk.set_skins(&[skin]);
        }
        if tick == 65 {
            for ik in &data.ik {
                if let Some(k) = data.ik_constraint(&ik.name) {
                    sk.set_ik_target(k, None);
                }
            }
        }
        if tick == 70 {
            sk.set_flip(true, false);
        }
        if tick == 75 {
            sk.set_flip(true, true);
        }
        sk.advance(tick, &mut fired);
        if tick % EVERY == 0 {
            let mut h = StateHasher::new();
            write_pose(&sk, &fired, &mut h);
            out.push(h.finish().to_hex());
            fired.clear();
        }
    }
    out
}
