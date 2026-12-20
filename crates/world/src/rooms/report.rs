//! Digests, JSON summaries and seed sweeps (room generator contract, rules 27 to 29).

use super::{Level, ObjectKind, Recipe, TemplateSet, generate, object_cell};
use crate::import::{PropertyMap, PropertyValue};
use crate::{TileCoord, TileRect};
use fixed::StateHash;
use game::StateHasher;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ops::Range;

fn write_str(h: &mut StateHasher, s: &str) {
    h.write_u32(s.len() as u32);
    for word in s.as_bytes().chunks(4) {
        let mut b = [0u8; 4];
        b[..word.len()].copy_from_slice(word);
        h.write_u32(u32::from_le_bytes(b));
    }
}

fn words(h: &mut StateHasher, values: &[u32]) {
    for &v in values {
        h.write_u32(v);
    }
}

fn write_rect(h: &mut StateHasher, r: TileRect) {
    words(h, &[r.min.x as u32, r.min.y as u32, r.size[0], r.size[1]]);
}

fn write_coord(h: &mut StateHasher, c: Option<TileCoord>) {
    h.write_u32(u32::from(c.is_some()));
    if let Some(c) = c {
        h.write_i32(c.x);
        h.write_i32(c.y);
    }
}

fn write_props(h: &mut StateHasher, props: &PropertyMap) {
    h.write_u32(props.len() as u32);
    for (key, value) in props {
        write_str(h, key);
        let text = |h: &mut StateHasher, tag: u32, s: &str| {
            h.write_u32(tag);
            write_str(h, s);
        };
        match value {
            PropertyValue::Bool(b) => words(h, &[0, u32::from(*b)]),
            PropertyValue::Int(i) => words(h, &[1, *i as u32, (*i >> 32) as u32]),
            PropertyValue::Float(f) => words(h, &[2, f.raw() as u32]),
            PropertyValue::String(s) => text(h, 3, s),
            PropertyValue::Color(s) => text(h, 4, s),
            PropertyValue::File(s) => text(h, 5, s),
            PropertyValue::Object(id) => words(h, &[6, *id]),
            PropertyValue::Class(s) => text(h, 7, s),
        }
    }
}

fn kind_name(kind: ObjectKind) -> &'static str {
    ["spawn", "loot", "marker"][kind as usize]
}

fn rect_json(r: TileRect) -> Value {
    json!([r.min.x, r.min.y, r.size[0], r.size[1]])
}

fn coord_json(c: Option<TileCoord>) -> Value {
    c.map_or(Value::Null, |c| json!([c.x, c.y]))
}

impl Level {
    /// A hash of everything in the level (rule 27): two levels with equal digests and summaries
    /// are the same level.
    pub fn digest(&self) -> StateHash {
        let mut h = StateHasher::new();
        words(&mut h, &[self.seed, self.attempt, self.sub_seed]);
        write_rect(&mut h, self.bounds);
        h.write(&self.tiles);
        h.write_u32(self.layers.len() as u32);
        for (name, map) in &self.layers {
            write_str(&mut h, name);
            h.write(map);
        }
        for room in &self.rooms {
            h.write_u32(room.node);
            write_str(&mut h, &room.template);
            write_str(&mut h, &room.tag);
            write_rect(&mut h, room.rect);
            h.write_u32(room.parent.unwrap_or(u32::MAX));
            h.write_u32(room.variants.len() as u32);
            for (group, option) in &room.variants {
                write_str(&mut h, group);
                write_str(&mut h, option);
            }
        }
        for link in &self.links {
            words(&mut h, &[link.parent, link.child, link.side as u32]);
            write_rect(&mut h, link.cells);
        }
        for o in &self.objects {
            words(&mut h, &[o.room, o.kind as u32]);
            write_str(&mut h, &o.class);
            write_str(&mut h, &o.name);
            words(
                &mut h,
                &[o.x, o.y, o.width, o.height].map(|v| v.raw() as u32),
            );
            h.write_u32(u32::from(o.pick.is_some()));
            if let Some(pick) = &o.pick {
                write_str(&mut h, pick);
            }
            write_props(&mut h, &o.properties);
        }
        write_coord(&mut h, self.start);
        write_coord(&mut h, self.exit);
        h.finish()
    }

    /// A small JSON description of the level (rule 29), with keys in alphabetical order.
    /// Rectangles are `[x, y, width, height]`, cells `[x, y]`; an object's `cell` is rule 24's.
    pub fn summary(&self) -> Value {
        let s = &self.stats;
        let rooms: Vec<Value> = self
            .rooms
            .iter()
            .map(|r| {
                json!({
                    "depth": r.depth, "main_path": r.main_path, "node": r.node, "parent": r.parent,
                    "rect": rect_json(r.rect), "required": r.required, "tag": r.tag,
                    "template": r.template, "variants": r.variants,
                })
            })
            .collect();
        let links: Vec<Value> = self.links.iter().map(|l| json!({
            "cells": rect_json(l.cells), "child": l.child, "parent": l.parent, "side": l.side.name(),
        })).collect();
        let objects: Vec<Value> = self.objects.iter().map(|o| json!({
            "cell": coord_json(Some(object_cell(o.x, o.y, o.width, o.height))), "class": o.class,
            "kind": kind_name(o.kind), "name": o.name, "pick": o.pick, "room": o.room,
        })).collect();
        json!({
            "attempt": self.attempt, "bounds": rect_json(self.bounds),
            "digest": self.digest().to_hex(), "exit": coord_json(self.exit), "links": links,
            "objects": objects, "recipe": self.recipe, "rooms": rooms, "seed": self.seed,
            "start": coord_json(self.start),
            "stats": {
                "attempts": s.attempts, "dead_ends": s.dead_ends, "main_rooms": s.main_rooms,
                "max_depth": s.max_depth, "path_steps": s.path_steps,
                "reachable_cells": s.reachable_cells, "rooms": s.rooms, "rooms_by_tag": s.rooms_by_tag,
            },
            "sub_seed": self.sub_seed,
        })
    }
}

/// What a sweep over many seeds found: successes, failures, and `[min, max, total]` of each
/// statistic over the successes (all zero when there are none).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SweepReport {
    pub seeds: u32,
    pub ok: u32,
    /// `(seed, error)` in seed order, at most `MAX_SWEEP_FAILURES` kept.
    pub failed: Vec<(u32, String)>,
    pub attempts: [u32; 3],
    pub rooms: [u32; 3],
    pub dead_ends: [u32; 3],
    pub path_steps: [u32; 3],
    pub tags: BTreeMap<String, [u32; 3]>,
}

/// The most failures a sweep keeps.
pub const MAX_SWEEP_FAILURES: usize = 100;

fn add(stat: &mut [u32; 3], value: u32, first: bool) {
    stat[0] = if first { value } else { stat[0].min(value) };
    stat[1] = stat[1].max(value);
    stat[2] = stat[2].saturating_add(value);
}

/// Generates every seed in `seeds` and reports on them.
pub fn sweep(templates: &TemplateSet, recipe: &Recipe, seeds: Range<u32>) -> SweepReport {
    let mut report = SweepReport::default();
    for seed in seeds {
        report.seeds += 1;
        let level = match generate(templates, recipe, seed) {
            Ok(level) => level,
            Err(e) => {
                if report.failed.len() < MAX_SWEEP_FAILURES {
                    report.failed.push((seed, e.to_string()));
                }
                continue;
            }
        };
        let (s, first) = (&level.stats, report.ok == 0);
        report.ok += 1;
        add(&mut report.attempts, s.attempts, first);
        add(&mut report.rooms, s.rooms, first);
        add(&mut report.dead_ends, s.dead_ends, first);
        add(&mut report.path_steps, s.path_steps.unwrap_or(0), first);
        for tag in recipe.tags() {
            let n = s.rooms_by_tag.get(tag).copied().unwrap_or(0);
            add(report.tags.entry(tag.to_owned()).or_default(), n, first);
        }
    }
    report
}

impl SweepReport {
    /// The report as JSON, keys in alphabetical order.
    pub fn summary(&self) -> Value {
        let failed: Vec<Value> = self
            .failed
            .iter()
            .map(|(s, e)| json!({"error": e, "seed": s}))
            .collect();
        json!({
            "attempts": self.attempts, "dead_ends": self.dead_ends, "failed": failed, "ok": self.ok,
            "path_steps": self.path_steps, "rooms": self.rooms, "seeds": self.seeds, "tags": self.tags,
        })
    }
}
