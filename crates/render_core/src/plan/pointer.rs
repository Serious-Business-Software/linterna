//! The cameras a plan gives the pointer and the audio listener (Fixed rule 8). The pointer camera is returned as an
//! equivalent window camera: one whose `screen_to_world` over the whole window lands where the chosen camera's
//! rectangle shows, through the upscale of a fixed resolution, so input code maps the mouse unchanged.

use super::{MAX_CAMERAS, upscale};
use crate::draw_list::{camera_for_view, camera_for_view_in};
use crate::present::Camera;
use fixed::Vec2Fx;
use game::render::{CameraDesc, RenderPlan, Resolution};
use game::{Fx, View};

/// The scene size and, for a fixed resolution, where the scene lands in an output of `out` pixels.
fn scene(plan: &RenderPlan, out: [u32; 2]) -> ([u32; 2], [i64; 4]) {
    match plan.resolution_mode() {
        Resolution::Native => (out, [0, 0, i64::from(out[0]), i64::from(out[1])]),
        Resolution::Fixed { size, scale, .. } => {
            let from = size.map(|n| u32::from(n).max(1));
            (from, upscale(from, out, scale))
        }
    }
}

/// The camera for the chosen `view` at the aspect of its rectangle `r`; the implicit camera (`None`) fits
/// `game_view` inside the safe part of its rectangle (`Pass::projection_in`).
fn project(view: Option<View>, game_view: &View, r: [u32; 4], safe: [f32; 4]) -> Camera {
    let aspect = r[2] as f32 / r[3] as f32;
    match view {
        Some(view) => camera_for_view(&view, aspect),
        None => camera_for_view_in(game_view, aspect, safe),
    }
}

/// The camera chosen by `flag` (the lowest id with it set, else the lowest id) among those that draw, with its
/// rectangle in a scene of `scene` pixels; the implicit camera over the whole scene when the plan has none.
fn chosen(
    plan: &RenderPlan,
    scene: [u32; 2],
    flag: fn(&CameraDesc) -> bool,
) -> (Option<View>, [u32; 4]) {
    let mut cams: Vec<_> = plan.cameras().iter().collect();
    cams.sort_by_key(|c| c.0);
    cams.truncate(MAX_CAMERAS);
    let drawn: Vec<_> = cams
        .into_iter()
        .filter_map(|(_, d)| Some((d, d.viewport.pixels(scene)?)))
        .collect();
    let pick = drawn.iter().find(|(d, _)| flag(d)).or(drawn.first());
    match pick {
        Some((d, rect)) => (Some(d.view), *rect),
        None => (None, [0, 0, scene[0], scene[1]]),
    }
}

/// The listener's camera: the chosen camera's view at the aspect of its rectangle, or `game_view` at the scene's.
pub fn listener_camera(plan: &RenderPlan, game_view: &View, out: [u32; 2]) -> Camera {
    listener_camera_in(plan, game_view, out, [0.0; 4])
}

/// `listener_camera` on a screen whose edges are partly covered, `safe` as `Pass::projection_in` takes it.
pub fn listener_camera_in(
    plan: &RenderPlan,
    game_view: &View,
    out: [u32; 2],
    safe: [f32; 4],
) -> Camera {
    let (scene, _) = scene(plan, out);
    let (view, r) = chosen(plan, scene, |d| d.listener);
    project(view, game_view, r, safe)
}

/// A camera for the whole `out`-pixel window that maps each window pixel to the world point the pointer camera
/// shows there. With no cameras and a native resolution it is `camera_for_view(game_view, out aspect)`.
pub fn pointer_camera(plan: &RenderPlan, game_view: &View, out: [u32; 2]) -> Camera {
    pointer_camera_in(plan, game_view, out, [0.0; 4])
}

/// `pointer_camera` on a screen whose edges are partly covered, `safe` as `Pass::projection_in` takes it, so the
/// pointer lands where the composer draws with the same safe area (`Composer::set_safe_area`).
pub fn pointer_camera_in(
    plan: &RenderPlan,
    game_view: &View,
    out: [u32; 2],
    safe: [f32; 4],
) -> Camera {
    let (scene, up) = scene(plan, out);
    let (view, r) = chosen(plan, scene, |d| d.pointer);
    let cam = project(view, game_view, r, safe);
    if plan.cameras().is_empty() && plan.resolution_mode() == Resolution::Native {
        return cam;
    }
    // Window pixel p is scene pixel (p - up.xy) * scene / up.wh, so its fraction t across the camera's rectangle is
    // n p - n up.xy - r.xy / r.wh with n = scene / (up.wh r.wh), and its offset from the camera's centre is
    // (2 t - 1) half across and (1 - 2 t) half down: a line in p. The window camera with the same line has half
    // extent n half out, and its centre is offset by that line's value at p = 0 plus (or, down, minus) its half.
    let axis = |i: usize, sign: f64| {
        let (n, half) = (
            f64::from(scene[i]) / up[i + 2] as f64 / f64::from(r[i + 2]),
            f64::from(cam.half_extent_units[i]),
        );
        let window_half = n * half * f64::from(out[i]);
        let at_zero =
            (-2.0 * n * up[i] as f64 - 2.0 * f64::from(r[i]) / f64::from(r[i + 2]) - 1.0) * half;
        (window_half, sign * (at_zero + window_half))
    };
    let ((hx, dx), (hy, dy)) = (axis(0, 1.0), axis(1, -1.0));
    let fx = |v: f64| {
        Fx((v * 65536.0)
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32)
    };
    Camera {
        center: cam.center.offset(Vec2Fx::new(fx(dx), fx(dy))),
        half_extent_units: [hx as f32, hy as f32],
    }
}
