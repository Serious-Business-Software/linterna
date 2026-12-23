//! 2x2 multi-view contact sheet (`active`, `top_ortho`, `side_ortho`, `three_quarter`).

use super::{CaptureCamera3d, CapturePassArg, capture_view, resolve_camera, scene_bounds, to_fx};
use crate::AgentError;
use crate::registry::DynSession;
use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{Camera3d, DrawList3d, Projection3d, SpatialWorld3d};
use game::{DrawList, RenderPlan};
use render::capture::Capturer;
use render::readback::RgbaImage;

fn blit(dst: &mut RgbaImage, src: &RgbaImage, ox: u32, oy: u32) {
    let w = src.width.min(dst.width.saturating_sub(ox)) as usize;
    let h = src.height.min(dst.height.saturating_sub(oy)) as usize;
    for y in 0..h {
        let s_off = y * src.width as usize * 4;
        let d_off = ((oy as usize + y) * dst.width as usize + ox as usize) * 4;
        dst.pixels[d_off..d_off + w * 4].copy_from_slice(&src.pixels[s_off..s_off + w * 4]);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_sheet_4up(
    capturer: &mut Capturer,
    base_3d: &DrawList3d,
    spatial: &SpatialWorld3d,
    draw_2d: &DrawList,
    plan: &RenderPlan,
    s: &dyn DynSession,
    size: [u32; 2],
    pass: Option<CapturePassArg>,
) -> Result<(RgbaImage, String), AgentError> {
    let [qw, qh] = [(size[0] / 2).max(2), (size[1] / 2).max(2)];
    let (c, r) = scene_bounds(base_3d, spatial, None);
    let pt = |dx: f32, dy: f32, dz: f32| {
        WorldPos3::from_units(to_fx(c[0] + dx), to_fx(c[1] + dy), to_fx(c[2] + dz))
    };
    let tgt = pt(0.0, 0.0, 0.0);
    let (near, far) = (Fx::ratio(1, 5), Fx::from_int(250));
    let ortho = Projection3d::Orthographic {
        half_height: to_fx((r * 1.35).max(3.0)),
        near,
        far,
    };
    let persp = Projection3d::Perspective {
        fov_y: Angle::from_degrees(55),
        near,
        far,
    };
    let active_cam = resolve_camera(base_3d, spatial, &CaptureCamera3d::Active)?;
    let d = (r * 2.4).max(4.0);
    let top_cam = Camera3d::look_at(pt(0.0, d * 2.0, 0.0), tgt, Vec3Fx::NEG_Z, ortho);
    let side_cam = Camera3d::look_at(pt(d * 2.0, 0.0, 0.0), tgt, Vec3Fx::Y, ortho);
    let tq_cam = Camera3d::look_at(pt(d * 0.7, d * 0.65, d * 0.85), tgt, Vec3Fx::Y, persp);

    let mut out = RgbaImage {
        width: size[0],
        height: size[1],
        pixels: vec![0; (size[0] * size[1] * 4) as usize],
    };
    let empty_2d = DrawList::default();
    let slots = [
        (0, 0, active_cam, draw_2d),
        (qw, 0, top_cam, &empty_2d),
        (0, qh, side_cam, &empty_2d),
        (qw, qh, tq_cam, &empty_2d),
    ];
    for (ox, oy, cam, d2) in slots {
        let mut l3 = base_3d.clone();
        l3.set_camera(cam);
        let q = capture_view(capturer, &l3, d2, plan, s, [qw, qh], pass, spatial)?;
        blit(&mut out, &q, ox, oy);
    }
    let desc = "3d capture sheet_4up: active, top_ortho, side_ortho, three_quarter".to_string();
    Ok((out, desc))
}
