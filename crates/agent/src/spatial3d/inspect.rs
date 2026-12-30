//! Pixel picking and target visibility/occlusion inspection for 3D sessions.

use super::{CaptureCamera3d, resolve_camera};
use crate::{AgentError, ErrorCode, Response, registry::DynSession};
use fixed::WorldPos3;
use game::{
    DrawList,
    d3::{Camera3d, DrawList3d, Projection3d, SpatialWorld3d},
};
use render::{capture::Capturer, d3::aov::CapturePass3d};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PixelHit3d {
    pub draw_id: u32,
    pub world_pos: [String; 3],
    pub depth: String,
    pub normal: [String; 3],
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PixelPick3d {
    pub pixel: [u32; 2],
    pub hit: Option<PixelHit3d>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Blocker3d {
    pub draw_id: u32,
    pub pixels: u32,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TargetVisibility3d {
    pub draw_id: u32,
    pub bbox: Option<[u32; 4]>,
    pub projected_pixels: u32,
    pub visible_pixels: u32,
    pub visible_fraction: String,
    pub blockers: Vec<Blocker3d>,
}

fn cap_err(e: impl std::fmt::Display) -> AgentError {
    AgentError {
        code: ErrorCode::Capture,
        message: e.to_string(),
        valid: Vec::new(),
    }
}

fn fmt_fx(v: f32) -> String {
    let s = format!("{v:.3}");
    match s.trim_end_matches('0').trim_end_matches('.') {
        "-0" | "" => "0".into(),
        t => t.into(),
    }
}

fn unproject_pixel(cam: Camera3d, size: [u32; 2], [px, py]: [u32; 2], depth: f32) -> [f32; 3] {
    let (w, h) = (size[0] as f32, size[1] as f32);
    let aspect = (w / h).max(1e-3);
    let nx = (px as f32 + 0.5) * 2.0 / w - 1.0;
    let ny = 1.0 - (py as f32 + 0.5) * 2.0 / h;
    let (vx, vy) = match cam.projection {
        Projection3d::Perspective { fov_y, .. } => {
            let t = ((fov_y.bits() as f64 / 4_294_967_296.0) * std::f64::consts::PI).tan() as f32;
            (nx * aspect * t * depth, ny * t * depth)
        }
        Projection3d::Orthographic { half_height, .. } => {
            let hh = (half_height.0 as f32 / 65536.0).max(1e-3);
            (nx * aspect * hh, ny * hh)
        }
    };
    let q = cam.orientation.components_q30();
    let [qx, qy, qz, qw] = q.map(|c| c as f32 / 1_073_741_824.0);
    let (tx, ty, tz) = (
        2.0 * (qy * -depth - qz * vy),
        2.0 * (qz * vx - qx * -depth),
        2.0 * (qx * vy - qy * vx),
    );
    let eye = WorldPos3::ORIGIN.delta_raw(cam.eye);
    [
        eye[0] as f32 / 65536.0 + vx + qw * tx + qy * tz - qz * ty,
        eye[1] as f32 / 65536.0 + vy + qw * ty + qz * tx - qx * tz,
        eye[2] as f32 / 65536.0 - depth + qw * tz + qx * ty - qy * tx,
    ]
}

pub fn inspect_session_3d(
    capturer: &mut Option<Capturer>,
    s: &dyn DynSession,
    size: Option<[u32; 2]>,
    camera_3d: Option<&CaptureCamera3d>,
    pixels: &[[u32; 2]],
    targets: &[u32],
) -> Result<Response, AgentError> {
    let size = size.unwrap_or([320, 180]);
    if size[0] == 0 || size[1] == 0 {
        return Err(cap_err("inspect_3d size must be non-zero"));
    }
    if pixels.len() > 64 || targets.len() > 32 {
        return Err(AgentError {
            code: ErrorCode::BadInputs,
            message: "inspect_3d supports at most 64 pixels and 32 targets".into(),
            valid: Vec::new(),
        });
    }
    let (mut draw_3d, mut spatial) = (DrawList3d::new(), SpatialWorld3d::new());
    s.draw_3d(&mut draw_3d);
    s.spatial_3d(&mut spatial);
    if draw_3d.items().is_empty() && draw_3d.cameras().is_empty() {
        return Ok(Response::Inspected3d {
            tick: s.tick(),
            has_3d: false,
            size,
            picks: pixels
                .iter()
                .map(|&pixel| PixelPick3d { pixel, hit: None })
                .collect(),
            visibility: Vec::new(),
        });
    }
    if camera_3d.is_some() || draw_3d.cameras().is_empty() {
        let spec = camera_3d.unwrap_or(&CaptureCamera3d::Active);
        draw_3d.set_camera(resolve_camera(&draw_3d, &spatial, spec)?);
    }
    let cam = draw_3d.cameras()[0];
    let cap = match capturer {
        Some(c) => c,
        None => capturer.insert(Capturer::new().map_err(cap_err)?),
    };
    let id_rb = cap.capture_ids_3d(&draw_3d, size).map_err(cap_err)?;
    let mut picks = Vec::with_capacity(pixels.len());
    if !pixels.is_empty() {
        let depth_rb = cap.capture_depth_3d(&draw_3d, size).map_err(cap_err)?;
        let empty = DrawList::default();
        let nrm = cap
            .capture_pass_3d(&draw_3d, &empty, size, CapturePass3d::WorldNormal)
            .map_err(cap_err)?;
        for &pixel @ [px, py] in pixels {
            let hit = (px < size[0] && py < size[1])
                .then(|| py as usize * size[0] as usize + px as usize)
                .and_then(|i| id_rb.ids[i].map(|draw_id| (i, draw_id)))
                .map(|(i, draw_id)| {
                    let d = depth_rb.depth_metres[i];
                    let np = nrm.pixel(px, py);
                    let normal = [0, 1, 2].map(|c| fmt_fx((np[c] as f32 / 255.0) * 2.0 - 1.0));
                    PixelHit3d {
                        draw_id,
                        world_pos: unproject_pixel(cam, size, pixel, d).map(fmt_fx),
                        depth: fmt_fx(d),
                        normal,
                    }
                });
            picks.push(PixelPick3d { pixel, hit });
        }
    }
    let mut visibility = Vec::with_capacity(targets.len());
    for &target_id in targets {
        let mut solo = DrawList3d::new();
        solo.set_camera(cam);
        solo.set_streaming_memory(draw_3d.streaming_memory());
        for (id, _, it) in draw_3d.items() {
            if *id == target_id {
                solo.push(*id, it.clone());
            }
        }
        let (mut bbox, mut projected, mut visible, mut bmap) = (None, 0u32, 0u32, BTreeMap::new());
        if !solo.items().is_empty() {
            let solo_rb = cap.capture_ids_3d(&solo, size).map_err(cap_err)?;
            for (idx, hit_solo) in solo_rb.ids.iter().enumerate() {
                if *hit_solo != Some(target_id) {
                    continue;
                }
                projected += 1;
                let (px, py) = ((idx as u32) % size[0], (idx as u32) / size[0]);
                let b = bbox.get_or_insert([px, py, px, py]);
                *b = [b[0].min(px), b[1].min(py), b[2].max(px), b[3].max(py)];
                match id_rb.ids[idx] {
                    Some(id) if id == target_id => visible += 1,
                    Some(other) => *bmap.entry(other).or_insert(0) += 1,
                    None => {}
                }
            }
        }
        let mut blockers: Vec<_> = bmap
            .into_iter()
            .map(|(draw_id, pixels)| Blocker3d { draw_id, pixels })
            .collect();
        blockers.sort_by(|a, b| b.pixels.cmp(&a.pixels).then(a.draw_id.cmp(&b.draw_id)));
        visibility.push(TargetVisibility3d {
            draw_id: target_id,
            bbox,
            projected_pixels: projected,
            visible_pixels: visible,
            visible_fraction: fmt_fx(visible as f32 / projected.max(1) as f32),
            blockers,
        });
    }
    Ok(Response::Inspected3d {
        tick: s.tick(),
        has_3d: true,
        size,
        picks,
        visibility,
    })
}
