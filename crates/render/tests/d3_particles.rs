//! Clouds of particles in the 3D picture: each look, both ways of blending, and their place among other items.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Material3d, ParticleBlend3d, ParticleCloud3d,
    ParticleDraw3d, ParticleLook3d, Pose3d, Primitive3d, Projection3d, Shading3d, Sky3d, Tonemap3d,
};
use game::render::Viewport;
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawList, Rgba, SpriteId};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [96, 96];
const SKY: Rgba = Rgba::new(100, 100, 100, 255);

/// A list with a camera at the origin that sees 8 units across, so that a pixel is a twelfth of one.
fn list(viewports: &[Viewport]) -> DrawList3d {
    let mut list = DrawList3d::new();
    for &viewport in viewports {
        let ahead = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-10));
        let projection = Projection3d::Orthographic {
            half_height: Fx::from_int(4),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        };
        let mut camera = Camera3d::look_at(WorldPos3::ORIGIN, ahead, Vec3Fx::Y, projection);
        camera.viewport = viewport;
        list.add_camera(camera);
    }
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(SKY)),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list
}

fn at(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

/// One particle two units wide.
fn cloud(offset: Vec3Fx, color: Rgba) -> ParticleCloud3d {
    ParticleCloud3d {
        origin: WorldPos3::ORIGIN,
        stamp: 0,
        look: ParticleLook3d::Soft,
        sprite: None,
        stretch: Fx::ONE,
        blend: ParticleBlend3d::Alpha,
        lit: false,
        glow: Fx::ONE,
        soft_floor: None,
        particles: vec![ParticleDraw3d {
            serial: 0,
            offset,
            velocity: Vec3Fx::ZERO,
            width: Fx::from_int(2),
            angle: Angle(0),
            color,
            frame: 0,
            born: None,
        }],
    }
}

fn unlit_box(z: i32, color: Rgba) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(z)),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d {
            shading: Shading3d::Unlit,
            alpha_mode: match color.a {
                255 => game::d3::AlphaMode3d::Opaque,
                _ => game::d3::AlphaMode3d::Blend,
            },
            ..Material3d::pbr(Color::Rgba(color))
        },
        cast_shadows: false,
    }
}

fn draw(list: &DrawList3d) -> RgbaImage {
    let mut capturer = Capturer::new().unwrap();
    capturer
        .capture_3d(list, &DrawList::default(), SIZE)
        .unwrap()
}

fn picture(clouds: impl IntoIterator<Item = ParticleCloud3d>) -> RgbaImage {
    let mut list = list(&[Viewport::FULL]);
    for (id, cloud) in clouds.into_iter().enumerate() {
        list.push(id as u32, DrawItem3d::Particles { cloud });
    }
    draw(&list)
}

/// The colour `x` and `y` pixels from the middle.
fn pixel(image: &RgbaImage, x: i32, y: i32) -> [u8; 3] {
    let [r, g, b, _] = image.pixel((48 + x) as u32, (48 + y) as u32);
    [r, g, b]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) <= 6)
}

const GREY: [u8; 3] = [100, 100, 100];
const WHITE: Rgba = Rgba::new(255, 255, 255, 255);

#[test]
fn the_shader_is_portable() {
    let shader = render::d3::particles::PARTICLES_3D_WGSL;
    assert_eq!(
        render::shader::portable_violations(shader),
        Vec::<String>::new()
    );
}

#[test]
fn a_soft_dot_is_round_and_fades_to_its_edge() {
    let image = picture([cloud(at(0, 0, -5), Rgba::new(255, 0, 0, 255))]);
    assert!(
        near(pixel(&image, 0, 0), [255, 0, 0]),
        "{:?}",
        pixel(&image, 0, 0)
    );
    let half_way = pixel(&image, 6, 0);
    assert!(
        half_way[0] > 150 && half_way[1] > 30 && half_way[1] < 95,
        "{half_way:?}"
    );
    for (x, y) in [(6, 0), (-7, 0), (0, 6), (0, -7)] {
        assert!(near(pixel(&image, x, y), half_way), "round");
    }
    assert!(near(pixel(&image, 11, 11), GREY), "no corners");
    assert!(near(pixel(&image, 13, 0), GREY));
}

#[test]
fn covering_darkens_and_glowing_only_adds() {
    let dark = Rgba::new(0, 0, 0, 255);
    let blue = Rgba::new(0, 0, 200, 255);
    let glowing = |color| ParticleCloud3d {
        blend: ParticleBlend3d::Add,
        ..cloud(at(0, 0, -5), color)
    };
    assert!(near(
        pixel(&picture([cloud(at(0, 0, -5), dark)]), 0, 0),
        [0; 3]
    ));
    assert!(near(pixel(&picture([glowing(dark)]), 0, 0), GREY));
    let lit_up = pixel(&picture([glowing(blue)]), 0, 0);
    assert!(
        near([lit_up[0], lit_up[1], 100], GREY) && lit_up[2] > 205,
        "{lit_up:?}"
    );
    let faint = ParticleCloud3d {
        glow: Fx::ratio(1, 4),
        ..glowing(blue)
    };
    let fainter = pixel(&picture([faint]), 0, 0)[2];
    assert!(fainter > 105 && fainter < lit_up[2] - 20, "{fainter}");
}

#[test]
fn a_streak_lies_along_its_movement() {
    let streak = |velocity| {
        let mut cloud = cloud(at(0, 0, -5), WHITE);
        (cloud.look, cloud.stretch) = (ParticleLook3d::Streak, Fx::from_int(2));
        cloud.particles[0].width = Fx::ratio(1, 2);
        cloud.particles[0].velocity = velocity;
        picture([cloud])
    };
    let across = streak(at(2, 0, 0));
    let down = streak(at(0, 2, 0));
    let slope = streak(at(1, 1, 0));
    let end_on = streak(at(0, 0, 2));
    assert!(pixel(&across, 14, 0)[0] > 150 && near(pixel(&across, 0, 6), GREY));
    assert!(pixel(&down, 0, 14)[0] > 150 && near(pixel(&down, 6, 0), GREY));
    assert!(pixel(&slope, 6, -7)[0] > 150 && near(pixel(&slope, 6, 6), GREY));
    assert!(pixel(&end_on, 0, 0)[0] > 220 && near(pixel(&end_on, 6, 6), GREY));
}

#[test]
fn particles_take_their_place_among_see_through_and_solid_items() {
    let red = cloud(at(0, 0, -9), Rgba::new(255, 0, 0, 255));
    let green = cloud(at(0, 0, -3), Rgba::new(0, 255, 0, 255));
    let with_box = |cloud: &ParticleCloud3d, color| {
        let mut list = list(&[Viewport::FULL]);
        list.push(
            1,
            DrawItem3d::Particles {
                cloud: cloud.clone(),
            },
        );
        list.push(2, unlit_box(-6, color));
        pixel(&draw(&list), 0, 0)
    };
    let glass = Rgba::new(0, 0, 255, 128);
    let behind = with_box(&red, glass);
    assert!(
        behind[0] > 100 && behind[2] > 100,
        "seen through the glass: {behind:?}"
    );
    let before = with_box(&green, glass);
    assert!(
        before[1] > 245 && before[2] < 40,
        "in front of the glass: {before:?}"
    );
    assert!(
        near(with_box(&red, Rgba::new(0, 0, 255, 255)), [0, 0, 255]),
        "hidden"
    );
    assert!(with_box(&green, Rgba::new(0, 0, 255, 255))[1] > 245);
    // Clouds are in order too, whichever was pushed first.
    for clouds in [[red.clone(), green.clone()], [green, red]] {
        let front = pixel(&picture(clouds), 0, 0);
        assert!(front[1] > 245 && front[0] < 40, "{front:?}");
    }
}

#[test]
fn every_camera_draws_every_cloud() {
    let mut split = list(&[Viewport::LEFT_HALF, Viewport::RIGHT_HALF]);
    let left = cloud(at(0, 2, -5), Rgba::new(255, 0, 0, 255));
    let right = cloud(at(0, -2, -5), Rgba::new(0, 0, 255, 255));
    split.push(1, DrawItem3d::Particles { cloud: left });
    split.push(2, DrawItem3d::Particles { cloud: right });
    let image = draw(&split);
    for x in [-24, 24] {
        assert!(near(pixel(&image, x, -24), [255, 0, 0]));
        assert!(near(pixel(&image, x, 24), [0, 0, 255]));
    }
}

static RECTS: [AtlasRect; 2] = [AtlasRect::new(0, 0, 0, 3, 2), AtlasRect::new(0, 3, 0, 3, 2)];
static SPRITES: [AtlasSprite; 1] = [AtlasSprite::new("flag", 0, 2)];

/// Two frames side by side, each three texels wide and two high: the first red with a clear corner, the second blue.
fn atlas() -> &'static Atlas {
    let texel = |i: usize| match (i % 6, i / 6) {
        (0, 0) => [0, 0, 0, 0],
        (0..3, _) => [255, 0, 0, 255],
        _ => [0, 0, 255, 255],
    };
    let rgba: Vec<u8> = (0..12).flat_map(texel).collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 6, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&rgba).unwrap();
    writer.finish().unwrap();
    let page: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    Box::leak(Box::new(Atlas {
        pages: Box::leak(Box::new([page])),
        rects: &RECTS,
        sprites: &SPRITES,
    }))
}

#[test]
fn a_sprite_shows_its_frame_in_its_own_shape() {
    let mut flag = cloud(at(0, 0, -5), WHITE);
    flag.sprite = Some(SpriteId::new(atlas(), 0));
    flag.particles[0].width = Fx::from_int(6);
    let mut second = flag.clone();
    second.particles[0].frame = 1;
    let (first, second) = (picture([flag]), picture([second]));
    assert!(near(pixel(&first, 0, 0), [255, 0, 0]));
    assert!(near(pixel(&first, -30, -18), GREY), "the clear corner");
    assert!(
        near(pixel(&first, -30, 18), [255, 0, 0]),
        "the right way up"
    );
    assert!(near(pixel(&first, 30, -18), [255, 0, 0]), "no bleeding");
    assert!(near(pixel(&second, -30, -18), [0, 0, 255]));
    assert!(near(pixel(&first, 0, 28), GREY), "as high as the frame");
}
