//! The lights of a scene fall on clouds of splats: each kind on the side it comes from, as strong as on a mesh, kept off
//! by what is in between, and the same for every camera.

mod support {
    pub mod live_splats;
}
use assets3d::{Splat3d, SplatExtras3d, SplatFacing3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::Color;
use game::Rgba;
use game::d3::{
    DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d, Primitive3d, Sky3d,
    SplatCloud3dId, SplatGloss3d, SplatLight3d, Tonemap3d,
};
use render::capture::Capturer;
use render::readback::RgbaImage;
use support::live_splats::*;

const GREY: [u8; 4] = [180, 180, 180, 255];
const LIT: Option<SplatLight3d> = Some(SplatLight3d {
    baked: Fx::ZERO,
    strength: Fx::ONE,
    gloss: SplatGloss3d::Packed,
});

/// A disc that faces along `n`, which is one unit long.
fn disc(place: [f32; 3], n: [f32; 3], wide: f32, color: [u8; 4]) -> Splat3d {
    // The turn that takes z to n, written without its largest part.
    let q = match n[2] > -0.999 {
        true => {
            let w = ((1.0 + n[2]) * 0.5).sqrt();
            [-n[1] / (2.0 * w), n[0] / (2.0 * w), 0.0, w]
        }
        false => [1.0, 0.0, 0.0, 0.0],
    };
    let most = (0..4).fold(0, |a, b| if q[b].abs() > q[a].abs() { b } else { a });
    let rest = (0..4)
        .filter(|i| *i != most)
        .map(|i| q[i] * q[most].signum());
    let bytes: Vec<u8> = rest
        .map(|v| (v * std::f32::consts::SQRT_2 * 127.0 + 128.0).round() as u8)
        .collect();
    Splat3d {
        left_out: most as u8,
        turn: [bytes[0], bytes[1], bytes[2]],
        ..splat(place, [size(wide), size(wide), 16], color)
    }
}

/// A ball one unit in radius, of discs on its surface.
fn ball() -> SplatCloud3dId {
    let count = 2_000;
    let one = |i: usize| {
        let z = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
        let (sin, cos) = (i as f32 * 2.399_963).sin_cos();
        let r = (1.0 - z * z).sqrt();
        let n = [r * cos, r * sin, z];
        disc(n, n, 0.06, GREY)
    };
    pack((0..count).map(one).collect(), &SplatExtras3d::default())
}

fn lamp(kind: Light3dKind, intensity: i32) -> DrawItem3d {
    DrawItem3d::Light {
        kind,
        color: WHITE,
        intensity: Fx::from_int(intensity),
        shadows: false,
    }
}

fn dim(list: &mut DrawList3d, sky: [u8; 3], ground: [u8; 3], strength: Fx) {
    let rgb = |[r, g, b]: [u8; 3]| Color::Rgba(Rgba::new(r, g, b, 255));
    list.set_environment(Environment3d {
        sky: Sky3d::Gradient {
            zenith: rgb(sky),
            horizon: rgb([0; 3]),
            nadir: rgb(ground),
        },
        ambient_intensity: strength,
        tonemap: Tonemap3d::None,
        ..Environment3d::default()
    });
}

/// How bright a place in hundredths of a unit from the middle is, where 40 pixels are a unit.
fn bright(image: &RgbaImage, x: i32, y: i32) -> u8 {
    image.pixel((80 + x * 2 / 5) as u32, (80 - y * 2 / 5) as u32)[1]
}

/// The left, right, upper and lower side of a cloud 3 units ahead in the light of `lamps`.
fn sides(cap: &mut Capturer, id: SplatCloud3dId, lamps: &[DrawItem3d]) -> [u8; 4] {
    let mut list = seen_from(at(0, 0, 0), flat());
    lamps.iter().for_each(|lamp| list.push(1, lamp.clone()));
    push(&mut list, 2, live(id, at(0, 0, -300), LIT), &[], false);
    let image = picture(cap, &list);
    [(-70, 0), (70, 0), (0, 70), (0, -70)].map(|(x, y)| bright(&image, x, y))
}

#[test]
fn each_kind_of_light_falls_on_the_side_it_comes_from() {
    let mut cap = Capturer::new().unwrap();
    let id = ball();
    let range = Fx::from_int(20);
    let spot = |pos, direction| Light3dKind::Spot {
        pos,
        direction,
        range,
        inner_cone: Angle::from_degrees(30),
        outer_cone: Angle::from_degrees(40),
    };
    let point = |pos| Light3dKind::Point { pos, range };
    let from = [
        // From the left, the right, above and below.
        [
            way(100, 0, 0),
            way(-100, 0, 0),
            way(0, -100, 0),
            way(0, 100, 0),
        ]
        .map(|direction| lamp(Light3dKind::Directional { direction }, 3)),
        [
            at(-400, 0, -300),
            at(400, 0, -300),
            at(0, 400, -300),
            at(0, -400, -300),
        ]
        .map(|pos| lamp(point(pos), 40)),
        [
            (at(-400, 0, -300), way(100, 0, 0)),
            (at(400, 0, -300), way(-100, 0, 0)),
            (at(0, 400, -300), way(0, -100, 0)),
            (at(0, -400, -300), way(0, 100, 0)),
        ]
        .map(|(pos, way)| lamp(spot(pos, way), 40)),
    ];
    for (kind, lamps) in from.iter().enumerate() {
        for (side, lamp) in lamps.iter().enumerate() {
            let found = sides(&mut cap, id, std::slice::from_ref(lamp));
            let other = side ^ 1;
            assert!(found[side] > 110, "{kind} {side}: {found:?}");
            assert!(found[other] < 25, "{kind} {side}: {found:?}");
        }
    }
    // A spot light that looks the other way.
    let away = lamp(spot(at(-400, 0, -300), way(-100, 0, 0)), 40);
    assert_eq!(sides(&mut cap, id, &[away]), [0; 4]);
}

#[test]
fn the_sky_is_above_and_the_ground_below() {
    let mut cap = Capturer::new().unwrap();
    let id = ball();
    let mut list = seen_from(at(0, 0, 0), flat());
    dim(&mut list, [255; 3], [0; 3], Fx::ONE);
    // A light that is too far away, or the sky would count as white all round.
    let pos = at(0, 9_000, 0);
    let range = Fx::ONE;
    list.push(1, lamp(Light3dKind::Point { pos, range }, 1));
    push(&mut list, 2, live(id, at(0, 0, -300), LIT), &[], false);
    let image = picture(&mut cap, &list);
    let [above, middle, below] = [85, 0, -85].map(|y| bright(&image, 0, y));
    assert!(
        above > middle + 15 && middle > below + 15,
        "{above} {middle} {below}"
    );
}

/// A board of splats, or a box of the same colour, turned about the upright axis, 3 units ahead.
fn board(list: &mut DrawList3d, splats: Option<SplatCloud3dId>, degrees: i32) {
    let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(degrees));
    if let Some(id) = splats {
        let mut item = live(id, at(0, 0, -300), LIT);
        if let DrawItem3d::LiveSplatCloud { pose, .. } = &mut item {
            pose.rot = turn;
        }
        return push(list, 2, item, &[], false);
    }
    let [r, g, b, a] = GREY;
    let mut material = Material3d::pbr(Color::Rgba(Rgba::new(r, g, b, a)));
    (material.roughness, material.metallic) = (255, 0);
    let board = DrawItem3d::Primitive {
        pose: Pose3d {
            pos: at(0, 0, -300),
            rot: turn,
        },
        scale: Vec3Fx::new(Fx::from_int(2), Fx::from_int(2), Fx::ratio(1, 100)),
        shape: Primitive3d::Box,
        material,
        cast_shadows: false,
    };
    list.push(2, board);
}

#[test]
fn it_is_as_bright_as_a_matt_mesh() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(wall(40, 1.0, GREY), &SplatExtras3d::default());
    let pos = at(50, 50, -100);
    let range = Fx::from_int(8);
    let scenes = [
        vec![sun(way(-40, -60, -100), false)],
        vec![lamp(Light3dKind::Point { pos, range }, 12)],
        // No light at all: both have the same stand-in.
        vec![],
    ];
    for (i, lamps) in scenes.iter().enumerate() {
        for degrees in [0, 40, -40] {
            let [splats, mesh] = [Some(id), None].map(|splats| {
                let mut list = seen_from(at(0, 0, 0), flat());
                dim(&mut list, [90, 120, 200], [60, 50, 40], Fx::ratio(3, 10));
                lamps.iter().for_each(|lamp| list.push(1, lamp.clone()));
                board(&mut list, splats, degrees);
                bright(&picture(&mut cap, &list), 0, 0)
            });
            // The mesh also shines a little, however rough it is.
            assert!(
                mesh > 40 && splats.abs_diff(mesh) <= 9,
                "{i} {degrees}: {splats} {mesh}"
            );
        }
    }
}

#[test]
fn its_own_light_can_be_kept() {
    let mut cap = Capturer::new().unwrap();
    let id = ball();
    let mut shot = |item: DrawItem3d| {
        let mut list = seen_from(at(0, 0, 0), flat());
        list.push(1, sun(way(100, 0, 0), false));
        list.push(2, item);
        picture(&mut cap, &list)
    };
    let look = |baked, strength| {
        Some(SplatLight3d {
            baked,
            strength,
            ..SplatLight3d::default()
        })
    };
    let pos = at(0, 0, -300);
    let plain = shot(plain(id, pos));
    let baked = shot(live(id, pos, look(Fx::ONE, Fx::ZERO)));
    assert!(apart(&plain, &baked, 0).0 <= 1);
    let dark = shot(live(id, pos, look(Fx::ZERO, Fx::ZERO)));
    assert_eq!(bright(&dark, 0, 0), 0);
    let some = shot(live(id, pos, look(Fx::ratio(1, 4), Fx::ONE)));
    let none = shot(live(id, pos, LIT));
    // The side away from the sun has only its own light left.
    assert!(bright(&some, 70, 0) > 60 && bright(&none, 70, 0) < 25);
}

#[test]
fn round_splats_are_lit_alike_from_everywhere() {
    let mut cap = Capturer::new().unwrap();
    let round = splat([0.0; 3], [size(0.4); 3], GREY);
    let id = pack(vec![round], &SplatExtras3d::default());
    let ways = [
        way(100, 0, 0),
        way(0, 0, -100),
        way(0, 0, 100),
        way(0, 100, 0),
    ];
    let found = ways.map(|direction| {
        let mut list = seen_from(at(0, 0, 0), flat());
        list.push(1, lamp(Light3dKind::Directional { direction }, 6));
        push(&mut list, 2, live(id, at(0, 0, -300), LIT), &[], false);
        bright(&picture(&mut cap, &list), 0, 0)
    });
    assert!(
        found[0] > 60 && found.iter().all(|v| *v == found[0]),
        "{found:?}"
    );
}

#[test]
fn a_pack_can_say_which_way_its_splats_face() {
    let mut cap = Capturer::new().unwrap();
    // They lie across z, and the pack says that they face half right.
    let half_right = SplatFacing3d {
        around: [128 + 64, 128],
        sure: 255,
    };
    let extras = SplatExtras3d {
        facings: vec![half_right; 400],
        ..SplatExtras3d::default()
    };
    let [lie, say] = [SplatExtras3d::default(), extras].map(|e| pack(wall(20, 1.0, GREY), &e));
    let mut lit = |id, direction| {
        let mut list = seen_from(at(0, 0, 0), flat());
        list.push(1, lamp(Light3dKind::Directional { direction }, 3));
        push(&mut list, 2, live(id, at(0, 0, -300), LIT), &[], false);
        bright(&picture(&mut cap, &list), 0, 0)
    };
    let (front, side) = (way(0, 0, -100), way(-100, 0, -100));
    assert!(lit(lie, front) > lit(lie, side) + 15);
    assert!(lit(say, side) > lit(say, front) + 15);
}

#[test]
fn a_bone_turns_a_splat_towards_the_light() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(wall(40, 1.0, GREY), &skin(1, (0..1_600).map(|_| 0)));
    let mut lit = |bone: Affine3| {
        let mut list = seen_from(at(0, 0, 0), flat());
        list.push(
            1,
            lamp(
                Light3dKind::Directional {
                    direction: way(-100, 0, -100),
                },
                3,
            ),
        );
        push(&mut list, 2, live(id, at(0, 0, -300), LIT), &[bone], false);
        bright(&picture(&mut cap, &list), 0, 0)
    };
    let [towards, still, away] = [45, 0, -45].map(|d| lit(turned(Vec3Fx::Y, d)));
    assert!(
        towards > still + 15 && still > 100 && away < 20,
        "{towards} {still} {away}"
    );
    // Stretched to the side, a slanted board faces more to the front, which a turn alone would not show.
    let slanted = turned(Vec3Fx::Y, 45);
    let wide = Vec3Fx::new(Fx::from_int(3), Fx::ONE, Fx::ONE);
    let wide = Affine3::from_trs(Vec3Fx::ZERO, QuatFx::IDENTITY, wide);
    let stretched = lit(wide.then(slanted));
    assert!(
        towards > stretched && stretched > still,
        "{towards} {stretched} {still}"
    );
}

#[test]
fn something_in_between_keeps_the_sun_off() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(wall(40, 1.0, GREY), &SplatExtras3d::default());
    let screen = |cloud: bool| match cloud {
        true => live(id, at(-100, 0, -200), None),
        false => DrawItem3d::Primitive {
            pose: Pose3d {
                pos: at(-100, 0, -200),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(2), Fx::from_int(2), Fx::ratio(1, 10)),
            shape: Primitive3d::Box,
            material: Material3d::pbr(WHITE),
            cast_shadows: true,
        },
    };
    // The sun comes from the left at 45 degrees. The screen is one unit nearer and one to the left, and out of the way of
    // the right half of the camera's view of the cloud behind it.
    for cloud in [false, true] {
        let mut shot = |shadows: bool| {
            let mut list = seen_from(at(0, 0, 0), flat());
            list.push(1, sun(way(100, 0, -100), shadows));
            push(&mut list, 2, live(id, at(0, 0, -300), LIT), &[], false);
            match screen(cloud) {
                item @ DrawItem3d::LiveSplatCloud { .. } => push(&mut list, 3, item, &[], true),
                item => list.push(3, item),
            }
            let image = picture(&mut cap, &list);
            [bright(&image, 30, 0), bright(&image, 60, 50)]
        };
        let (open, shaded) = (shot(false), shot(true));
        assert!(open.iter().all(|v| *v > 100), "{cloud}: {open:?}");
        assert!(shaded.iter().all(|v| *v < 10), "{cloud}: {shaded:?}");
    }
}

/// A sheet of discs of very different sizes, each a little out of line.
fn rough(seed: usize) -> SplatCloud3dId {
    let mix = |i: usize, k: usize| ((i + seed) * k * 7_919 % 1_000) as f32 / 1_000.0;
    let one = |i: usize| {
        let place = [
            mix(i, 13) * 2.0 - 1.0,
            mix(i, 29) * 2.0 - 1.0,
            mix(i, 53) * 0.02,
        ];
        let lean = [mix(i, 71) * 0.4 - 0.2, mix(i, 97) * 0.4 - 0.2, 1.0f32];
        let long = lean.iter().map(|v| v * v).sum::<f32>().sqrt();
        let wide = 0.02 * (mix(i, 31) * 2.0).exp();
        disc(place, lean.map(|v| v / long), wide, GREY)
    };
    pack((0..4_000).map(one).collect(), &SplatExtras3d::default())
}

#[test]
fn a_cloud_hardly_shades_itself_where_the_sun_reaches_it() {
    let mut cap = Capturer::new().unwrap();
    let clouds = [
        ball(),
        pack(wall(40, 1.0, GREY), &SplatExtras3d::default()),
        rough(3),
    ];
    for (i, id) in clouds.into_iter().enumerate() {
        for direction in [way(0, 0, -100), way(100, -30, -100), way(200, 0, -100)] {
            let mut shot = |cast| {
                let mut list = seen_from(at(0, 0, 0), flat());
                list.push(1, sun(direction, true));
                push(&mut list, 2, live(id, at(0, 0, -300), LIT), &[], cast);
                picture(&mut cap, &list)
            };
            let (open, own) = (shot(false), shot(true));
            let places = (-60..=60)
                .step_by(6)
                .flat_map(|y| (-60..=60).step_by(6).map(move |x| (x, y)));
            let pairs: Vec<_> = places
                .map(|(x, y)| {
                    (
                        f32::from(bright(&open, x, y)),
                        f32::from(bright(&own, x, y)),
                    )
                })
                .filter(|(open, _)| *open > 60.0)
                .collect();
            let darker = pairs.iter().map(|(open, own)| (open - own) / open);
            let mean = darker.clone().sum::<f32>() / pairs.len() as f32;
            let worst = darker.fold(0.0, f32::max);
            assert!(
                pairs.len() > 100 && mean < 0.03 && worst < 0.3,
                "{i} {direction:?}: {mean} {worst}"
            );
        }
    }
}

#[test]
fn each_half_of_a_split_screen_is_what_its_camera_alone_sees() {
    let mut cap = Capturer::new().unwrap();
    let id = ball();
    let mut list = seen_from(at(0, 0, 0), perspective());
    list.push(1, sun(way(100, -50, -30), true));
    push(&mut list, 2, live(id, at(0, 0, -300), LIT), &[], true);
    let mut cameras = [*list.cameras().first().unwrap(); 2];
    // The second is behind the ball and looks back.
    let (eye, ahead) = (at(0, 100, -700), WorldPos3::ORIGIN);
    cameras[1] = game::d3::Camera3d::look_at(eye, ahead, Vec3Fx::Y, perspective());
    for (i, camera) in (0..).zip(&mut cameras) {
        camera.viewport.x = Fx::ratio(i, 2);
        camera.viewport.w = Fx::ratio(1, 2);
    }
    let alone = cameras.map(|camera| {
        list.set_camera(camera);
        picture(&mut cap, &list)
    });
    list.set_camera(cameras[0]);
    list.add_camera(cameras[1]);
    let split = picture(&mut Capturer::new().unwrap(), &list);
    for (x, y) in (0..160).flat_map(|y| (0..160).map(move |x| (x, y))) {
        let of = &alone[usize::from(x >= 80)];
        assert_eq!(split.pixel(x, y), of.pixel(x, y), "{x} {y}");
    }
}
