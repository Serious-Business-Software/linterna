//! Draws a room with torches whose lamps cast shadows, without a window.
//!
//! It needs `--features d3` and does not compile without it.
//!
//! `cargo run --release -p render --features d3 --example lamp_shadows room.png` draws it without the shadows, and below
//! that with them.

use anyhow::{Context, Result};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, LampShadows3d, Light3dKind, Lighting3d,
    Material3d, Pose3d, Primitive3d, Projection3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;

/// Whether things that keep still cast shadows, and whether those that move do.
type Casters = [bool; 2];
const ALL: Casters = [true, true];

fn fx(v: f32) -> Fx {
    Fx((v * 65536.0) as i32)
}

fn at([x, y, z]: [f32; 3]) -> WorldPos3 {
    WorldPos3::from_units(fx(x), fx(y), fx(z))
}

fn thing(
    place: [f32; 3],
    size: [f32; 3],
    shape: Primitive3d,
    shade: u8,
    cast_shadows: bool,
) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos: at(place),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::new(fx(size[0]), fx(size[1]), fx(size[2])),
        shape,
        material: Material3d::pbr(Color::Rgba(Rgba::new(shade, shade, shade - 20, 255))),
        cast_shadows,
    }
}

/// A hall of 32 by 20 units with 21 pillars, 120 crates, 40 balls and 8 torches, as many of which cast as asked. With
/// `moves` the balls roll.
fn room(frame: i32, lamps: usize, moves: bool, casters: Casters) -> DrawList3d {
    let mut list = DrawList3d::new();
    let turn = frame as f32 * 0.05;
    let eye = [turn.sin() * 11.0, 2.2, 7.5];
    let to = [turn.sin() * 5.0, 1.0, -3.0];
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(65),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list.set_camera(Camera3d::look_at(at(eye), at(to), Vec3Fx::Y, projection));
    list.set_environment(Environment3d {
        ambient_intensity: Fx::ratio(1, 20),
        ..Environment3d::default()
    });
    list.set_lighting(Lighting3d::LIGHTS_ONLY);
    let put = |list: &mut DrawList3d, place, size, shape, shade, still: bool| {
        let casts = casters[usize::from(!still)];
        list.push(1, thing(place, size, shape, shade, casts));
    };
    let block = Primitive3d::Box;
    put(
        &mut list,
        [0.0, -0.5, 0.0],
        [34.0, 1.0, 22.0],
        block,
        150,
        true,
    );
    put(
        &mut list,
        [0.0, 6.5, 0.0],
        [34.0, 1.0, 22.0],
        block,
        120,
        true,
    );
    for side in [-1.0, 1.0] {
        put(
            &mut list,
            [16.5 * side, 3.0, 0.0],
            [1.0, 6.0, 20.0],
            block,
            140,
            true,
        );
        put(
            &mut list,
            [0.0, 3.0, 10.5 * side],
            [32.0, 6.0, 1.0],
            block,
            140,
            true,
        );
    }
    for i in 0..21 {
        let place = [(i % 7) as f32 * 4.6 - 13.8, 3.0, (i / 7) as f32 * 6.0 - 6.0];
        put(
            &mut list,
            place,
            [0.9, 6.0, 0.9],
            Primitive3d::Cylinder,
            170,
            true,
        );
    }
    for i in 0..120 {
        let (x, z) = (
            (i * 37 % 120) as f32 * 0.26 - 15.5,
            (i * 53 % 119) as f32 * 0.16 - 9.4,
        );
        let size = 0.35 + (i % 5) as f32 * 0.12;
        put(&mut list, [x, size / 2.0, z], [size; 3], block, 190, true);
    }
    for i in 0..40 {
        let along = i as f32 * 0.7 + if moves { turn * 3.0 } else { 0.0 };
        let place = [
            along.sin() * (4.0 + i as f32 * 0.25),
            0.3,
            along.cos() * 8.0,
        ];
        put(&mut list, place, [0.6; 3], Primitive3d::Sphere, 220, !moves);
    }
    for i in 0..8 {
        let kind = Light3dKind::Point {
            pos: at([(i % 4) as f32 * 8.5 - 12.0, 2.6, (i / 4) as f32 * 7.0 - 3.5]),
            range: Fx::from_int(11),
        };
        let light = DrawItem3d::Light {
            kind,
            color: Color::Rgba(Rgba::new(255, 190, 120, 255)),
            intensity: fx(9.0 + i as f32),
            shadows: i < lamps,
        };
        list.push(2, light);
    }
    if lamps > 0 {
        list.set_lamp_shadows(LampShadows3d::default());
    }
    list
}

fn picture(path: &str) -> Result<()> {
    let size = [960, 540];
    let mut capturer = Capturer::new()?;
    let mut pixels = Vec::new();
    for lamps in [0, 8] {
        let list = room(6, lamps, false, ALL);
        pixels.extend(
            capturer
                .capture_3d(&list, &DrawList::default(), size)?
                .pixels,
        );
    }
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(file, size[0], 2 * size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}

fn main() -> Result<()> {
    let path = std::env::args().nth(1);
    picture(&path.context("needs a path for a PNG")?)
}
