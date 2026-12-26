#![cfg(feature = "d3")]
//! A lower level of detail draws the same 3D picture from fewer pixels, and touches nothing drawn in 2D.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d, Shading3d, Sky3d, Tonemap3d,
};
use game::render::{Detail, HudResolution, Quality, RenderPlan, Resolution, Scale, Viewport};
use game::{Color, DrawItem, DrawList, Rgba, Space, View};
use render::capture::Capturer;
use render::d3::detail::detail_cost;
use render::readback::RgbaImage;
use render_core::game_frame::GameFrame;

const SIZE: [u32; 2] = [320, 180];

fn unlit_box(x: i32, z: i32, color: Rgba) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::from_units(Fx::from_int(x), Fx::ZERO, Fx::from_int(z)),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d {
            shading: Shading3d::Unlit,
            ..Material3d::pbr(Color::Rgba(color))
        },
        cast_shadows: false,
    }
}

fn camera(z: i32, viewport: Viewport) -> Camera3d {
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let target = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(z));
    let mut cam = Camera3d::look_at(WorldPos3::default(), target, Vec3Fx::Y, proj);
    cam.viewport = viewport;
    cam
}

fn list(sky: Rgba) -> DrawList3d {
    let mut list = DrawList3d::new();
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(sky)),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list
}

fn draw(cap: &mut Capturer, detail: Detail, list: &DrawList3d, hud: &DrawList) -> RgbaImage {
    cap.composer().set_detail(detail);
    cap.capture_3d(list, hud, SIZE).unwrap()
}

/// The most two pictures differ by at one of `at`.
fn apart(a: &RgbaImage, b: &RgbaImage, at: &[(u32, u32)]) -> u8 {
    let one = |&(x, y): &(u32, u32)| {
        let (p, q) = (a.pixel(x, y), b.pixel(x, y));
        (0..3).map(|i| p[i].abs_diff(q[i])).max().unwrap()
    };
    at.iter().map(one).max().unwrap()
}

#[test]
fn a_lower_level_is_the_same_picture_from_fewer_pixels() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut scene = list(Rgba::rgb(20, 30, 90));
    scene.set_camera(camera(-4, Viewport::FULL));
    scene.push(1, unlit_box(0, -4, Rgba::rgb(220, 60, 20)));
    let full = draw(&mut cap, Detail::Full, &scene, &DrawList::default());
    let middles = [(160, 90), (150, 80), (20, 20), (300, 160)];
    for detail in [Detail::High, Detail::Medium, Detail::Low] {
        let img = draw(&mut cap, detail, &scene, &DrawList::default());
        assert!(apart(&full, &img, &middles) <= 2, "{detail:?}");
        assert_ne!(img.pixels, full.pixels, "{detail:?} has softer edges");
    }
    let again = draw(&mut cap, Detail::Full, &scene, &DrawList::default());
    assert_eq!(again.pixels, full.pixels, "going back up leaves no trace");
}

#[test]
fn split_screen_halves_do_not_mix_when_enlarged() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut scene = list(Rgba::rgb(0, 0, 0));
    scene.set_camera(camera(-4, Viewport::LEFT_HALF));
    scene.add_camera(camera(4, Viewport::RIGHT_HALF));
    // Each camera is right in front of a wall that fills its half.
    for (id, z, color) in [(1, -1, Rgba::rgb(255, 0, 0)), (2, 1, Rgba::rgb(0, 0, 255))] {
        let mut wall = unlit_box(0, z, color);
        if let DrawItem3d::Primitive { scale, .. } = &mut wall {
            *scale = Vec3Fx::new(Fx::from_int(8), Fx::from_int(8), Fx::ONE);
        }
        scene.push(id, wall);
    }
    let img = draw(&mut cap, Detail::Low, &scene, &DrawList::default());
    for y in [1, 90, 178] {
        assert_eq!(img.pixel(159, y)[..3], [255, 0, 0]);
        assert_eq!(img.pixel(160, y)[..3], [0, 0, 255]);
    }
}

#[test]
fn a_hud_over_3d_stays_sharp() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut scene = list(Rgba::rgb(20, 30, 90));
    scene.set_camera(camera(-4, Viewport::FULL));
    let mut hud = DrawList::default();
    hud.push_in(
        Space::Screen,
        9,
        true,
        DrawItem::Rect {
            center: fixed::WorldPos::from_units(Fx::from_int(200), Fx::from_int(200)),
            half: fixed::Vec2Fx::new(Fx::from_int(101), Fx::from_int(61)),
            color: Color::White,
        },
    );
    let full = draw(&mut cap, Detail::Full, &scene, &hud);
    let low = draw(&mut cap, Detail::Low, &scene, &hud);
    assert_eq!(full.pixels, low.pixels);
}

#[test]
fn a_game_that_chose_its_own_size_keeps_it() {
    let fixed = Resolution::Fixed {
        size: [160, 90],
        scale: Scale::Fit,
        hud: HudResolution::Native,
    };
    let low = detail_cost(Detail::Low);
    assert_eq!(low.size([160, 90], fixed), [160, 90]);
    assert_eq!(low.size([2622, 1206], Resolution::Native), [1311, 603]);
    let full = detail_cost(Detail::Full);
    assert_eq!(full.size([2622, 1206], Resolution::Native), [2622, 1206]);
}

#[test]
fn every_level_costs_no_more_than_the_one_above() {
    let costs = Detail::ALL.map(detail_cost);
    for pair in costs.windows(2) {
        assert!(pair[1].pixels < pair[0].pixels);
        assert!(pair[1].shadow_map <= pair[0].shadow_map);
        assert!(pair[1].glow <= pair[0].glow);
    }
    assert!(
        Detail::ALL
            .iter()
            .all(|&d| Detail::named(d.name()) == Some(d))
    );
}

/// A box over a floor under a slanted sun.
fn shadowed() -> DrawList3d {
    let mut scene = list(Rgba::rgb(20, 30, 90));
    scene.set_camera(camera(-4, Viewport::FULL));
    for (id, y, size) in [(1, 0, [1, 1, 1]), (2, -2, [12, 1, 12])] {
        scene.push(
            id,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::ZERO, Fx::from_int(y), Fx::from_int(-5)),
                    rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(20)),
                },
                scale: Vec3Fx::new(
                    Fx::from_int(size[0]),
                    Fx::from_int(size[1]),
                    Fx::from_int(size[2]),
                ),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::White),
                cast_shadows: true,
            },
        );
    }
    scene.push(
        3,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 3)),
            },
            color: Color::White,
            intensity: Fx::from_int(3),
            shadows: true,
        },
    );
    scene
}

/// A picture at `detail` of a game that chose its own size, so only the shadow map and the glow follow the level.
fn at_its_own_size(cap: &mut Capturer, detail: Detail, scene: &DrawList3d) -> Vec<u8> {
    let view = View {
        center: fixed::WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    };
    let mut plan = RenderPlan::default();
    plan.resolution(Resolution::Fixed {
        size: SIZE.map(|side| side as u16),
        scale: Scale::Fit,
        hud: HudResolution::Native,
    });
    cap.composer().set_detail(detail);
    let hud = DrawList::default();
    let frame = GameFrame::still_3d(&hud, scene, &plan, view, None, 255, 0, 60);
    cap.capture_frame(&frame, SIZE).unwrap().0.pixels
}

#[test]
fn each_level_draws_its_own_shadow_map() {
    let mut cap = Capturer::new().expect("headless gpu");
    // No tone map, so no glow.
    let scene = shadowed();
    let [full, high, medium, low] = Detail::ALL.map(|d| at_its_own_size(&mut cap, d, &scene));
    assert_ne!(full, high, "2048 and 1024");
    assert_eq!(high, medium, "both 1024");
    assert_ne!(medium, low, "1024 and 512");
}

#[test]
fn only_the_upper_levels_glow() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut scene = list(Rgba::rgb(0, 0, 0));
    scene.set_environment(Environment3d {
        tonemap: Tonemap3d::Aces,
        ..scene.environment()
    });
    scene.set_camera(camera(-4, Viewport::FULL));
    let mut lamp = unlit_box(0, -4, Rgba::rgb(0, 0, 0));
    if let DrawItem3d::Primitive { material, .. } = &mut lamp {
        material.emissive = Rgba::rgb(255, 255, 255);
        material.emissive_strength = Fx::from_int(8);
    }
    scene.push(1, lamp);
    let [full, high, medium, low] = Detail::ALL.map(|d| at_its_own_size(&mut cap, d, &scene));
    assert_eq!(full, high, "both glow");
    assert_ne!(high, medium, "no glow from Medium down");
    assert_eq!(medium, low);
}

#[test]
fn asking_for_reduced_quality_reaches_the_shadow_map() {
    let scene = shadowed();
    let draw = |asked: Option<Quality>, planned: Option<Quality>| {
        let mut cap = Capturer::with_shaders(&[], asked).expect("headless gpu");
        let view = View {
            center: fixed::WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(9),
        };
        let mut plan = RenderPlan::default();
        if let Some(quality) = planned {
            plan.quality(quality);
        }
        let hud = DrawList::default();
        let frame = GameFrame::still_3d(&hud, &scene, &plan, view, None, 255, 0, 60);
        cap.capture_frame(&frame, SIZE).unwrap().0.pixels
    };
    let reduced = draw(Some(Quality::Reduced), None);
    assert_eq!(reduced, draw(None, Some(Quality::Reduced)));
    assert_ne!(reduced, draw(Some(Quality::Full), None));
}
