//! Clouds of splats that follow bones, in the picture: where the bones have them, in the right order, left out when out of
//! view, each for itself, and the same however the game got to that tick.

mod support {
    pub mod live_splats;
}
use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use game::d3::{DrawList3d, SplatCloud3dId};
use game::{Color, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;
use support::live_splats::*;

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const STAY: Affine3 = Affine3::IDENTITY;

/// A red splat to the left and a blue one to the right, each with a bone, and a third bone that moves nothing.
fn pair() -> SplatCloud3dId {
    let big = [size(0.2); 3];
    let splats = vec![
        splat([-0.5, 0.0, 0.0], big, RED),
        splat([0.5, 0.0, 0.0], big, BLUE),
    ];
    pack(splats, &skin(3, 0..2))
}

/// The cloud 3 units ahead.
fn shown(id: SplatCloud3dId, bones: &[Affine3]) -> DrawList3d {
    let mut list = seen_from(at(0, 0, 0), flat());
    push(&mut list, 1, live(id, at(0, 0, -300), None), bones, false);
    list
}

/// What a place in hundredths of a unit from the middle shows, where 40 pixels are a unit.
fn seen(image: &RgbaImage, x: i32, y: i32) -> [u8; 3] {
    let [r, g, b, _] = image.pixel((80 + x * 2 / 5) as u32, (80 - y * 2 / 5) as u32);
    [r, g, b]
}

fn is_red([r, _, b]: [u8; 3]) -> bool {
    r > 200 && b < 80
}

fn is_blue([r, _, b]: [u8; 3]) -> bool {
    b > 200 && r < 80
}

#[test]
fn bones_at_rest_change_nothing_and_others_move_their_splats() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(
        wall(20, 1.0, [200, 120, 40, 230]),
        &skin(2, (0..400).map(|i| (i % 20 / 10) as u8)),
    );
    let mut still = seen_from(at(0, 0, 0), flat());
    still.push(1, plain(id, at(0, 0, -300)));
    let still = picture(&mut cap, &still);
    let rest = picture(&mut cap, &shown(id, &[STAY; 2]));
    let (most, _) = apart(&still, &rest, 0);
    assert!(most <= 1, "{most}");
    // The right half goes up by one unit.
    let bent = picture(&mut cap, &shown(id, &[STAY, moved(way(0, 100, 0))]));
    let lit = |x, y| seen(&bent, x, y)[0] > 150;
    assert_eq!(
        [lit(-50, -50), lit(50, -50), lit(-50, 150), lit(50, 150)],
        [true, false, false, true]
    );
}

#[test]
fn a_bone_turns_and_stretches_its_splats() {
    let mut cap = Capturer::new().unwrap();
    // 0.4 units long and 0.05 thick.
    let id = pack(
        vec![splat([0.0; 3], [size(0.4), size(0.05), 16], RED)],
        &skin(1, 0..1),
    );
    let mut lit = |bone: Affine3| {
        let image = picture(&mut cap, &shown(id, &[bone]));
        [(40, 0), (0, 40), (30, 30)].map(|(x, y)| seen(&image, x, y)[0] > 100)
    };
    assert_eq!(lit(STAY), [true, false, false]);
    assert_eq!(lit(turned(Vec3Fx::Z, 90)), [false, true, false]);
    assert_eq!(lit(turned(Vec3Fx::Z, 45)), [false, false, true]);
    let taller = Vec3Fx::new(Fx::ONE, Fx::from_int(8), Fx::ONE);
    let taller = Affine3::from_trs(Vec3Fx::ZERO, QuatFx::IDENTITY, taller);
    assert_eq!(lit(taller), [true, true, true]);
}

#[test]
fn splats_cover_each_other_as_the_bones_have_them() {
    let mut cap = Capturer::new().unwrap();
    let id = pair();
    let (left, right) = (way(-50, 0, 0), way(50, 0, 0));
    let mut middle = |red: i32, blue: i32| {
        let red = moved(right.add_sat(way(0, 0, red)));
        let blue = moved(left.add_sat(way(0, 0, blue)));
        seen(&picture(&mut cap, &shown(id, &[red, blue])), 0, 0)
    };
    assert!(is_red(middle(50, 0)));
    assert!(is_blue(middle(0, 50)));
    // Back again.
    assert!(is_red(middle(50, 0)));
}

#[test]
fn a_bone_brings_splats_into_view_and_takes_them_out() {
    let mut cap = Capturer::new().unwrap();
    let id = pair();
    let mut count = |x: i32, cloud: i32| {
        let mut list = seen_from(at(0, 0, 0), flat());
        let item = live(id, at(cloud, 0, -300), None);
        push(&mut list, 1, item, &[moved(way(x, 0, 0)); 2], false);
        let image = picture(&mut cap, &list);
        let drawn = cap.composer().d3().splat_stats().splats;
        (drawn, is_red(seen(&image, -50, 0)))
    };
    assert_eq!(count(0, 0), (2, true));
    assert_eq!(count(900, 0), (0, false));
    // The cloud's own place is out of view, but not where its bones have it.
    assert_eq!(count(0, -900), (0, false));
    assert_eq!(count(900, -900), (2, true));
}

#[test]
fn clouds_with_one_pack_have_a_pose_each() {
    let mut cap = Capturer::new().unwrap();
    let id = pair();
    let (up, down) = (moved(way(0, 100, 0)), moved(way(0, -100, 0)));
    let shot = |cap: &mut Capturer, ids: [u32; 3]| {
        let mut list = seen_from(at(0, 0, 0), flat());
        push(
            &mut list,
            ids[0],
            live(id, at(0, 0, -300), None),
            &[up; 2],
            false,
        );
        push(
            &mut list,
            ids[1],
            live(id, at(0, 0, -300), None),
            &[down; 2],
            false,
        );
        list.push(ids[2], plain(id, at(0, 0, -300)));
        picture(cap, &list)
    };
    let image = shot(&mut cap, [1, 2, 3]);
    for y in [100, 0, -100] {
        assert!(
            is_red(seen(&image, -50, y)) && is_blue(seen(&image, 50, y)),
            "{y}"
        );
    }
    assert_eq!(cap.composer().d3().splat_stats().poses, 2);
    // Also when they have one id.
    let same = shot(&mut cap, [1, 1, 1]);
    assert_eq!(image.pixels, same.pixels);
}

#[test]
fn a_split_screen_poses_once_and_shows_what_each_camera_alone_does() {
    let mut cap = Capturer::new().unwrap();
    let id = pair();
    let bones = [moved(way(30, 60, -40)), turned(Vec3Fx::Y, 70)];
    let mut list = shown(id, &bones);
    let mut cameras = [*list.cameras().first().unwrap(); 2];
    cameras[1].eye = at(60, 20, 0);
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
    let mut cap = Capturer::new().unwrap();
    let split = picture(&mut cap, &list);
    let stats = cap.composer().d3().splat_stats();
    assert_eq!((stats.poses, stats.sorts), (1, 2));
    for (x, y) in (0..160).flat_map(|y| (0..160).map(move |x| (x, y))) {
        let of = &alone[usize::from(x >= 80)];
        assert_eq!(split.pixel(x, y), of.pixel(x, y), "{x} {y}");
    }
    // Nothing moved, so nothing is done again.
    picture(&mut cap, &list);
    let stats = cap.composer().d3().splat_stats();
    assert_eq!((stats.poses, stats.sorts), (0, 0));
}

#[test]
fn a_tick_looks_the_same_whatever_was_drawn_before() {
    let id = pair();
    let pose = |i: i32| [moved(way(i * 20, 0, i * 30)), turned(Vec3Fx::Y, i * 25)];
    let mut cap = Capturer::new().unwrap();
    let mut played = RgbaImage {
        ..picture(&mut cap, &shown(id, &pose(0)))
    };
    for i in 1..5 {
        played = picture(&mut cap, &shown(id, &pose(i)));
    }
    picture(&mut cap, &shown(id, &[]));
    let back = picture(&mut cap, &shown(id, &pose(4)));
    let alone = picture(&mut Capturer::new().unwrap(), &shown(id, &pose(4)));
    assert!(played.pixels == alone.pixels && back.pixels == alone.pixels);
}

#[test]
fn a_posed_cloud_is_drawn_among_other_see_through_things() {
    let mut cap = Capturer::new().unwrap();
    let id = pair();
    let mut list = shown(id, &[moved(way(0, 0, 60)), moved(way(0, 0, -60))]);
    let glass = game::d3::Material3d {
        shading: game::d3::Shading3d::Unlit,
        alpha_mode: game::d3::AlphaMode3d::Blend,
        ..game::d3::Material3d::pbr(Color::Rgba(Rgba::new(0, 255, 0, 128)))
    };
    let pane = game::d3::DrawItem3d::Primitive {
        pose: game::d3::Pose3d {
            pos: at(0, 0, -300),
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::new(Fx::from_int(3), Fx::from_int(3), Fx::ratio(1, 50)),
        shape: game::d3::Primitive3d::Box,
        material: glass,
        cast_shadows: false,
    };
    list.push(2, pane);
    let image = picture(&mut cap, &list);
    // The pane is behind the red splat and in front of the blue one.
    let (red, blue) = (seen(&image, -50, 0), seen(&image, 50, 0));
    assert!(red[0] > 240 && red[1] < 60, "{red:?}");
    assert!(blue[1] > 120 && blue[2] < 240, "{blue:?}");
}
