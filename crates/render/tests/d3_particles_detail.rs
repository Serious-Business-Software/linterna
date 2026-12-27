//! A lower level of detail draws fewer particles, as bright together, and never touches the simulation.

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawList3d, EmitShape3d, Emitter3d, Emitter3dConfig, Environment3d, ParticleBlend3d,
    Projection3d, Sky3d, Tonemap3d,
};
use game::render::{Detail, HudResolution, RenderPlan, Resolution, Scale};
use game::{Color, DrawList, Rgba, StateHasher, View};
use render::capture::Capturer;
use render::d3::detail::detail_cost;
use render_core::game_frame::GameFrame;

const SIZE: [u32; 2] = [128, 128];

/// Small dots spread over the picture.
fn emitter(count: u32) -> Emitter3d {
    let text = |t: &str| t.to_string();
    let config = Emitter3dConfig {
        shape: EmitShape3d::Box {
            half: [text("3.5"), text("3.5"), text("1")],
        },
        speed: [text("0"), text("0")],
        size: vec![text("0.25")],
        colors: vec![Color::Rgba(Rgba::new(90, 90, 90, 255))],
        blend: ParticleBlend3d::Add,
        cap: count,
        ..Emitter3dConfig::default()
    };
    let place = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-5));
    let mut emitter = Emitter3d::new(&config, place).unwrap();
    emitter.burst(count);
    emitter.tick(5, 0, 0);
    emitter
}

fn hash(emitter: &Emitter3d) -> String {
    let mut h = StateHasher::new();
    emitter.hash(&mut h);
    format!("{:?}", h.finish())
}

/// The picture at `detail`, at the game's own size, so that only the particles follow the level.
fn picture(capturer: &mut Capturer, emitter: &Emitter3d, detail: Detail) -> Vec<u8> {
    let mut list = DrawList3d::new();
    let ahead = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10));
    let projection = Projection3d::Orthographic {
        half_height: Fx::from_int(4),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::ORIGIN,
        ahead,
        Vec3Fx::Y,
        projection,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::new(0, 0, 0, 255))),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    emitter.draw(&mut list, 1);
    let mut plan = RenderPlan::default();
    plan.resolution(Resolution::Fixed {
        size: SIZE.map(|side| side as u16),
        scale: Scale::Fit,
        hud: HudResolution::Native,
    });
    let view = View {
        center: fixed::WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    };
    capturer.composer().set_detail(detail);
    let hud = DrawList::default();
    let frame = GameFrame::still_3d(&hud, &list, &plan, view, None, 255, 0, 60);
    capturer.capture_frame(&frame, SIZE).unwrap().0.pixels
}

/// The light of a picture added up, and the pixels with any.
fn light(pixels: &[u8]) -> (f64, usize) {
    let linear = |p: &[u8]| (f64::from(p[1]) / 255.0).powf(2.2);
    let total = pixels.chunks_exact(4).map(linear).sum();
    (total, pixels.chunks_exact(4).filter(|p| p[1] > 8).count())
}

#[test]
fn lower_levels_draw_fewer_particles_with_the_same_light() {
    let mut capturer = Capturer::new().unwrap();
    let many = emitter(500);
    let before = hash(&many);
    let [full, high, medium, low] = Detail::ALL.map(|d| picture(&mut capturer, &many, d));
    assert_eq!(full, high, "both draw them all");
    let [(all, wide), (_, middle), (some, few)] = [&full, &medium, &low].map(|p| light(p));
    assert!(wide > middle && middle > few, "{wide} {middle} {few}");
    assert!((some / all - 1.0).abs() < 0.3, "{some} {all}");
    assert_eq!(hash(&many), before);
}

#[test]
fn a_small_cloud_keeps_all_its_particles() {
    let mut capturer = Capturer::new().unwrap();
    let small = emitter(30);
    let [full, _, _, low] = Detail::ALL.map(|d| picture(&mut capturer, &small, d));
    assert!(full.iter().any(|&v| v > 60 && v < 255));
    assert_eq!(full, low);
}

#[test]
fn every_level_draws_no_more_than_the_one_above() {
    let shares = Detail::ALL.map(|d| detail_cost(d).particles);
    assert_eq!(shares[0], 100);
    assert!(shares.windows(2).all(|pair| pair[1] <= pair[0]));
    assert!(shares[3] < 50);
}
