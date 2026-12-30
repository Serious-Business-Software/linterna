//! 3D camera overrides and scene bounds for agent inspection and multi-view captures.

mod check;
mod debug;
mod inspect;
mod sheet;

pub use check::{SpatialCheckReport, SpatialFinding3d, SpatialRule3d, check_session_3d};
pub(crate) use debug::capture_view;
pub use debug::render_capture_3d;
pub use inspect::{Blocker3d, PixelHit3d, PixelPick3d, TargetVisibility3d, inspect_session_3d};

use crate::{AgentError, ErrorCode};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawItem3d, DrawList3d, Projection3d, SpatialWorld3d, blob_box_at};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CaptureCamera3d {
    Active,
    Bookmark(String),
    LookAt {
        eye: [f32; 3],
        target: [f32; 3],
        fov_deg: Option<f32>,
    },
    Orbit {
        target: [f32; 3],
        yaw_deg: f32,
        pitch_deg: f32,
        distance: f32,
    },
    FrameIds(Vec<u32>),
    #[serde(rename = "sheet_4up")]
    Sheet4Up,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapturePassArg {
    Color,
    Depth,
    Normal,
    Id,
    Wireframe,
    /// Each cluster of a large mesh in a color of its own.
    Clusters,
    /// How much detail each part and each cluster is drawn with, from red for all of it.
    DetailLevels,
    Colliders,
    Navmesh,
}

pub fn to_fx(v: f32) -> Fx {
    Fx((v.clamp(-32767.0, 32767.0) * 65536.0).round() as i32)
}

pub fn to_vec3(v: [f32; 3]) -> Vec3Fx {
    Vec3Fx::new(to_fx(v[0]), to_fx(v[1]), to_fx(v[2]))
}

pub fn to_deg_angle(deg: f32) -> Angle {
    let scaled = ((deg.rem_euclid(360.0) as f64) * 4_294_967_296.0 / 360.0).round() as u32;
    Angle::from_bits(scaled)
}

fn err_bad(msg: impl Into<String>, valid: Vec<String>) -> AgentError {
    AgentError {
        code: ErrorCode::BadInputs,
        message: msg.into(),
        valid,
    }
}

/// Two opposite corners of the box around a cloud or a mesh, or none when it has nothing in it.
fn corners(found: Option<(WorldPos3, Vec3Fx)>) -> Vec<[f32; 3]> {
    let Some((middle, half)) = found else {
        return Vec::new();
    };
    let middle = WorldPos3::ORIGIN.delta_raw(middle);
    let half = [half.x, half.y, half.z].map(|v| i64::from(v.raw()));
    let corner = |way: i64| [0, 1, 2].map(|i| (middle[i] + way * half[i]) as f32 / 65536.0);
    vec![corner(-1), corner(1)]
}

pub fn scene_bounds(
    list: &DrawList3d,
    spatial: &SpatialWorld3d,
    ids: Option<&[u32]>,
) -> ([f32; 3], f32) {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    fn grow(lo: &mut [f32; 3], hi: &mut [f32; 3], c: [f32; 3], r: f32) {
        for i in 0..3 {
            lo[i] = lo[i].min(c[i] - r);
            hi[i] = hi[i].max(c[i] + r);
        }
    }
    let pos_f = |p: WorldPos3| {
        WorldPos3::ORIGIN
            .delta_raw(p)
            .map(|raw| raw as f32 / 65536.0)
    };
    let want = |id: u32| ids.is_none_or(|f| f.is_empty() || f.contains(&id));
    for (id, _, item) in list.items() {
        if !want(*id) {
            continue;
        }
        match item {
            DrawItem3d::Primitive { pose, scale, .. }
            | DrawItem3d::Mesh { pose, scale, .. }
            | DrawItem3d::SkinnedMesh { pose, scale, .. } => {
                let r = [scale.x, scale.y, scale.z]
                    .map(|x| (x.raw().abs() as f32 / 65536.0) * 0.5)
                    .into_iter()
                    .fold(0.25f32, f32::max);
                grow(&mut lo, &mut hi, pos_f(pose.pos), r);
            }
            DrawItem3d::Billboard { pos, size, .. } => {
                let r = (size.x.raw().max(size.y.raw()) as f32 / 65536.0) * 0.5;
                grow(&mut lo, &mut hi, pos_f(*pos), r.max(0.25));
            }
            DrawItem3d::SplatCloud {
                pose, scale, cloud, ..
            }
            | DrawItem3d::LiveSplatCloud {
                pose, scale, cloud, ..
            } => {
                for corner in corners(cloud.box_at(pose.pos, pose.rot, *scale)) {
                    grow(&mut lo, &mut hi, corner, 0.0);
                }
            }
            DrawItem3d::GeneratedMesh {
                pose, scale, mesh, ..
            } => {
                for corner in corners(mesh.box_at(pose.pos, pose.rot, *scale)) {
                    grow(&mut lo, &mut hi, corner, 0.0);
                }
            }
            DrawItem3d::RiggedMesh {
                pose,
                scale,
                mesh,
                skin_pose,
                ..
            } => {
                let bones = list.skin_slice(*skin_pose);
                for corner in corners(mesh.box_at(bones, pose.pos, pose.rot, *scale)) {
                    grow(&mut lo, &mut hi, corner, 0.0);
                }
            }
            DrawItem3d::Field { field, .. } => {
                let found = field.bounds();
                let middle = WorldPos3::ORIGIN.offset(found.center());
                for corner in corners(Some((middle, found.half_extents()))) {
                    grow(&mut lo, &mut hi, corner, 0.0);
                }
            }
            DrawItem3d::Blob { pose, blob, .. } => {
                for corner in corners(blob_box_at(blob, *pose)) {
                    grow(&mut lo, &mut hi, corner, 0.0);
                }
            }
            // Smoke and rain reach far past what a scene is about, so they count only when asked for.
            DrawItem3d::Particles { cloud } if ids.is_some_and(|f| f.contains(id)) => {
                for corner in corners(cloud.bounds()) {
                    grow(&mut lo, &mut hi, corner, 0.0);
                }
            }
            _ => {}
        }
    }
    if lo[0] > hi[0] {
        for b in &spatial.bodies {
            if want(b.draw_id) {
                let bb = b.shape.bounds();
                let (c, h) = (bb.center(), bb.half_extents());
                let r = [h.x, h.y, h.z]
                    .map(|v| v.raw() as f32 / 65536.0)
                    .into_iter()
                    .fold(0.5f32, f32::max);
                grow(
                    &mut lo,
                    &mut hi,
                    [c.x, c.y, c.z].map(|v| v.raw() as f32 / 65536.0),
                    r,
                );
            }
        }
    }
    if lo[0] > hi[0] {
        for (_, _, item) in list.items().iter().filter(|(id, _, _)| want(*id)) {
            if let DrawItem3d::Particles { cloud } = item {
                for corner in corners(cloud.bounds()) {
                    grow(&mut lo, &mut hi, corner, 0.0);
                }
            }
        }
    }
    if lo[0] > hi[0] {
        return ([0.0, 0.0, 0.0], 6.0);
    }
    let center = [0, 1, 2].map(|i| 0.5 * (lo[i] + hi[i]));
    let [dx, dy, dz] = [0, 1, 2].map(|i| hi[i] - lo[i]);
    let rad = (0.5 * (dx * dx + dy * dy + dz * dz).sqrt()).max(1.5);
    (center, rad)
}

pub fn resolve_camera(
    base: &DrawList3d,
    spatial: &SpatialWorld3d,
    spec: &CaptureCamera3d,
) -> Result<Camera3d, AgentError> {
    let proj = |fov_deg: f32| Projection3d::Perspective {
        fov_y: to_deg_angle(fov_deg.clamp(15.0, 130.0)),
        near: Fx::ratio(1, 5),
        far: Fx::from_int(250),
    };
    let (center, rad) = scene_bounds(base, spatial, None);
    let fallback = || {
        let eye = [
            center[0] + rad * 1.4,
            center[1] + rad * 1.1,
            center[2] + rad * 1.8,
        ];
        Camera3d::look_at(
            WorldPos3::from_units(to_fx(eye[0]), to_fx(eye[1]), to_fx(eye[2])),
            WorldPos3::from_units(to_fx(center[0]), to_fx(center[1]), to_fx(center[2])),
            Vec3Fx::Y,
            proj(58.0),
        )
    };
    match spec {
        CaptureCamera3d::Active | CaptureCamera3d::Sheet4Up => {
            Ok(base.cameras().first().copied().unwrap_or_else(fallback))
        }
        CaptureCamera3d::Bookmark(name) => {
            if let Some(lm) = spatial.landmarks.iter().find(|l| l.name == *name) {
                Ok(Camera3d {
                    eye: lm.pos,
                    orientation: lm.rot,
                    projection: proj(60.0),
                    viewport: game::render::Viewport::FULL,
                })
            } else {
                let valid = spatial.landmarks.iter().map(|l| l.name.clone()).collect();
                Err(err_bad(format!("unknown bookmark {name:?}"), valid))
            }
        }
        CaptureCamera3d::LookAt {
            eye,
            target,
            fov_deg,
        } => {
            let (e, t) = (to_vec3(*eye), to_vec3(*target));
            let up = if (e.x - t.x).abs() < Fx::ratio(1, 64) && (e.z - t.z).abs() < Fx::ratio(1, 64)
            {
                Vec3Fx::NEG_Z
            } else {
                Vec3Fx::Y
            };
            Ok(Camera3d::look_at(
                WorldPos3::from_units(e.x, e.y, e.z),
                WorldPos3::from_units(t.x, t.y, t.z),
                up,
                proj(fov_deg.unwrap_or(60.0)),
            ))
        }
        CaptureCamera3d::Orbit {
            target,
            yaw_deg,
            pitch_deg,
            distance,
        } => {
            let q = QuatFx::from_yaw_pitch_roll(
                to_deg_angle(*yaw_deg),
                to_deg_angle((*pitch_deg).clamp(-85.0, 85.0)),
                Angle::ZERO,
            );
            let e = to_vec3(*target) + q.rotate(Vec3Fx::Z) * to_fx(distance.max(0.25));
            let t = to_vec3(*target);
            Ok(Camera3d::look_at(
                WorldPos3::from_units(e.x, e.y, e.z),
                WorldPos3::from_units(t.x, t.y, t.z),
                Vec3Fx::Y,
                proj(60.0),
            ))
        }
        CaptureCamera3d::FrameIds(ids) => {
            let (c, r) = scene_bounds(base, spatial, Some(ids));
            let d = r * 2.4;
            let eye = [c[0] + d * 0.55, c[1] + d * 0.45, c[2] + d * 0.7];
            Ok(Camera3d::look_at(
                WorldPos3::from_units(to_fx(eye[0]), to_fx(eye[1]), to_fx(eye[2])),
                WorldPos3::from_units(to_fx(c[0]), to_fx(c[1]), to_fx(c[2])),
                Vec3Fx::Y,
                proj(55.0),
            ))
        }
    }
}
