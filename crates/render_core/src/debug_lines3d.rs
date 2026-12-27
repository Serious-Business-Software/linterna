//! Debug lines as the ends a graphics card draws, blended between ticks.

use crate::frame3d::rel_lerp;
use fixed::WorldPos3;
use game::d3::{DebugLine3d, DrawList3d};
use std::collections::{HashMap, VecDeque};

/// One end of a line on the graphics card.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DebugLineVert3d {
    /// Its place relative to the camera.
    pub pos: [f32; 3],
    /// The colour in sRGB and its alpha.
    pub color: [u8; 4],
}

/// The debug lines of a frame, two ends each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DebugLines3d {
    /// Those that solid things hide.
    pub depth_tested: Vec<DebugLineVert3d>,
    /// Those that show through everything.
    pub xray: Vec<DebugLineVert3d>,
}

impl DebugLines3d {
    /// The lines of the current list as seen between the cameras `pe` and `ce`, `t` of the way from the previous list.
    /// The nth line of an id moves from the nth of that id in the previous list, if there were as many and no item with
    /// the id is snapped. Any other line stands still in the world, like an item that is new.
    pub(crate) fn new(
        [pl, cl]: [&DrawList3d; 2],
        [pe, ce]: [WorldPos3; 2],
        t: f32,
    ) -> DebugLines3d {
        let mut out = DebugLines3d::default();
        if cl.debug_lines().is_empty() {
            return out;
        }
        let mut last: HashMap<u32, VecDeque<&DebugLine3d>> = HashMap::new();
        for (id, line) in pl.debug_lines() {
            last.entry(*id).or_default().push_back(line);
        }
        let mut counts: HashMap<u32, usize> = HashMap::new();
        for (id, _) in cl.debug_lines() {
            *counts.entry(*id).or_default() += 1;
        }
        last.retain(|id, lines| counts.get(id) == Some(&lines.len()));
        for (id, snapped, _) in cl.items() {
            if *snapped {
                last.remove(id);
            }
        }
        for (id, line) in cl.debug_lines() {
            let from = last.get_mut(id).and_then(VecDeque::pop_front);
            let from = from.unwrap_or(line);
            let c = line.color.rgba();
            let group = match line.xray {
                true => &mut out.xray,
                false => &mut out.depth_tested,
            };
            group.extend(
                [(from.from, line.from), (from.to, line.to)].map(|(before, now)| DebugLineVert3d {
                    pos: rel_lerp(pe, before, ce, now, t),
                    color: [c.r, c.g, c.b, c.a],
                }),
            );
        }
        out
    }
}
