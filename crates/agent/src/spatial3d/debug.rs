//! Diagnostic collider/navmesh scene builders, AOV pass routing, and `render_capture_3d`.

use super::{CaptureCamera3d, CapturePassArg, resolve_camera, sheet};
use crate::registry::DynSession;
use crate::{AgentError, ErrorCode};
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::*;
use game::{Color, DrawList, RenderPlan, Rgba, ScreenSetup};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::d3::aov::CapturePass3d;
use render::readback::RgbaImage;

fn cap_err(e: impl std::fmt::Display) -> AgentError {
    AgentError {
        code: ErrorCode::Capture,
        message: e.to_string(),
        valid: Vec::new(),
    }
}

pub(crate) fn debug_scene(cam: Camera3d, spatial: &SpatialWorld3d, navmesh: bool) -> DrawList3d {
    let mut out = DrawList3d::new();
    out.set_camera(cam);
    out.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::new(28, 34, 44, 255))),
        ambient_intensity: Fx::ratio(3, 5),
        fog: None,
        tonemap: Tonemap3d::None,
    });
    let dir = Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 3));
    out.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional { direction: dir },
            color: Color::White,
            intensity: Fx::from_int(2),
            shadows: false,
        },
    );
    let shad = if navmesh {
        Shading3d::Unlit
    } else {
        Shading3d::Pbr
    };
    let wp = |p: Vec3Fx| WorldPos3::from_units(p.x, p.y, p.z);
    let mut push = |id, g: (WorldPos3, QuatFx, Vec3Fx, Primitive3d), c: (u8, u8, u8)| {
        let material = Material3d {
            shading: shad,
            ..Material3d::pbr(Color::Rgba(Rgba::new(c.0, c.1, c.2, 255)))
        };
        out.push(
            id,
            DrawItem3d::Primitive {
                pose: Pose3d { pos: g.0, rot: g.1 },
                scale: g.2,
                shape: g.3,
                material,
                cast_shadows: false,
            },
        );
    };
    if navmesh {
        let s = Vec3Fx::new(Fx::ONE, Fx::ratio(1, 8), Fx::ONE);
        for (i, t) in spatial.nav_tris.iter().enumerate() {
            let c = (t.verts[0] + t.verts[1] + t.verts[2]) * Fx::ratio(1, 3);
            let rgb = if t.walkable {
                (64, 210, 118)
            } else {
                (210, 64, 72)
            };
            push(
                100 + i as u32,
                (wp(c), QuatFx::IDENTITY, s, Primitive3d::Box),
                rgb,
            );
        }
        return out;
    }
    let two = Fx::from_int(2);
    for (i, b) in spatial.bodies.iter().enumerate() {
        let rgb = match b.role {
            ColliderRole3d::Static => (96, 158, 224),
            ColliderRole3d::Dynamic => (240, 178, 64),
            ColliderRole3d::Trigger => (72, 224, 188),
        };
        let (p, r, s, sh) = match b.shape {
            SpatialShape3d::Aabb(a) => (
                a.center(),
                QuatFx::IDENTITY,
                a.half_extents() * two,
                Primitive3d::Box,
            ),
            SpatialShape3d::Sphere { center, radius } => (
                center,
                QuatFx::IDENTITY,
                Vec3Fx::splat(radius * two),
                Primitive3d::Sphere,
            ),
            SpatialShape3d::CapsuleY {
                base,
                radius,
                height,
            } => (
                base + Vec3Fx::new(Fx::ZERO, height.div(two), Fx::ZERO),
                QuatFx::IDENTITY,
                Vec3Fx::new(radius * two, height, radius * two),
                Primitive3d::Box,
            ),
            SpatialShape3d::Box {
                center,
                half_extents,
                rot,
            } => (center, rot, half_extents * two, Primitive3d::Box),
        };
        push(10 + i as u32, (wp(p), r, s, sh), rgb);
    }
    let lm_s = Vec3Fx::new(Fx::ratio(2, 5), Fx::ONE, Fx::ratio(2, 5));
    for (i, lm) in spatial.landmarks.iter().enumerate() {
        push(
            10_000 + i as u32,
            (lm.pos, lm.rot, lm_s, Primitive3d::Cone),
            (236, 92, 212),
        );
    }
    for (i, (_, field)) in spatial.fields.iter().enumerate() {
        let item = DrawItem3d::Field {
            field: field.clone(),
            look: FieldLook3d::colors(&[Color::Rgba(Rgba::new(96, 158, 224, 255))]),
            cast_shadows: false,
        };
        out.push(9_000 + i as u32, item);
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn capture_view(
    capturer: &mut Capturer,
    list_3d: &DrawList3d,
    list_2d: &DrawList,
    plan: &RenderPlan,
    s: &dyn DynSession,
    size: [u32; 2],
    pass: Option<CapturePassArg>,
    spatial: &SpatialWorld3d,
) -> Result<(RgbaImage, Vec<String>), AgentError> {
    let mut active_list = list_3d.clone();
    let cam = if let Some(c) = active_list.cameras().first().copied() {
        c
    } else {
        let c = resolve_camera(list_3d, spatial, &CaptureCamera3d::Active)?;
        active_list.set_camera(c);
        c
    };
    let p = pass.unwrap_or(CapturePassArg::Color);
    let aov = match p {
        CapturePassArg::Color => {
            let f = GameFrame::still_3d(
                list_2d,
                &active_list,
                plan,
                s.view(),
                s.background(),
                s.ambient(),
                s.tick(),
                s.tick_rate(),
            );
            let (image, report) = capturer.capture_frame(&f, size).map_err(cap_err)?;
            return Ok((image, report.fallbacks));
        }
        CapturePassArg::Depth => CapturePass3d::Depth,
        CapturePassArg::Normal => CapturePass3d::WorldNormal,
        CapturePassArg::Id => CapturePass3d::ObjectId,
        CapturePassArg::Wireframe => CapturePass3d::Wireframe,
        CapturePassArg::Clusters => CapturePass3d::Clusters,
        CapturePassArg::DetailLevels => CapturePass3d::DetailLevels,
        CapturePassArg::Colliders | CapturePassArg::Navmesh => {
            let dbg = debug_scene(cam, spatial, p == CapturePassArg::Navmesh);
            return capturer
                .capture_3d(&dbg, &DrawList::default(), size)
                .map(|image| (image, Vec::new()))
                .map_err(cap_err);
        }
    };
    capturer
        .capture_pass_3d(&active_list, list_2d, size, aov)
        .map(|image| (image, Vec::new()))
        .map_err(cap_err)
}

pub(super) fn describe_fallbacks(desc: &mut String, fallbacks: impl IntoIterator<Item = String>) {
    for fallback in fallbacks {
        desc.push_str("; fallback: ");
        desc.push_str(&fallback);
    }
}

pub fn render_capture_3d(
    capturer: &mut Capturer,
    s: &dyn DynSession,
    size: [u32; 2],
    camera_3d: Option<&CaptureCamera3d>,
    pass: Option<CapturePassArg>,
) -> Result<(RgbaImage, String), AgentError> {
    let mut draw_2d = DrawList::default();
    let mut draw_3d = DrawList3d::new();
    let mut spatial = SpatialWorld3d::new();
    s.draw(&mut draw_2d);
    ui::draw_capture_on(&s.ui_tree(), &s.view(), s.screen(), &mut draw_2d);
    s.draw_3d(&mut draw_3d);
    s.spatial_3d(&mut spatial);
    let mut plan = RenderPlan::default();
    s.render(&mut plan);
    capturer.set_screen(ScreenSetup {
        screen: s.screen(),
        ..ScreenSetup::default()
    });
    if matches!(camera_3d, Some(CaptureCamera3d::Sheet4Up)) {
        return sheet::render_sheet_4up(
            capturer, &draw_3d, &spatial, &draw_2d, &plan, s, size, pass,
        );
    }
    if let Some(cam_spec) = camera_3d {
        draw_3d.set_camera(resolve_camera(&draw_3d, &spatial, cam_spec)?);
    }
    let (img, fallbacks) =
        capture_view(capturer, &draw_3d, &draw_2d, &plan, s, size, pass, &spatial)?;
    let mut desc = format!(
        "3d capture: items={}, bodies={}, landmarks={}, pass={:?}",
        draw_3d.items().len(),
        spatial.bodies.len(),
        spatial.landmarks.len(),
        pass.unwrap_or(CapturePassArg::Color)
    );
    describe_fallbacks(&mut desc, fallbacks);
    Ok((img, desc))
}
