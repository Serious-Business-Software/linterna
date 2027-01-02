//! Characters that share a pose have its bones laid out once, and look as if each had a pose of its own.

mod support {
    pub mod crowd;
}

use fixed::Fx;
use game::DrawList;
use render::capture::{CapturePass3d, Capturer};
use support::crowd::{Actor, Body, SIZE, draw, packed, rows, scene, sheet};

/// Draws both ways, checks that they look the same, and gives how many times bones were laid out in each.
fn laid_out(actors: &[Actor]) -> [u32; 2] {
    let mut cap = Capturer::new().unwrap();
    let (shared, stats) = draw(&mut cap, &scene(actors, true));
    let (apart, more) = draw(&mut cap, &scene(actors, false));
    assert!(shared == apart);
    let (none, _) = draw(&mut cap, &scene(&[], true));
    assert!(shared != none);
    let same = |s: render::d3::ViewStats3d| (s.parts, s.hidden, s.triangles, s.shadow_triangles);
    assert_eq!(same(stats), same(more));
    [stats.poses, more.poses]
}

#[test]
fn bones_are_laid_out_once_for_each_pose() {
    let body = Body::Made(sheet(12, 0));
    assert_eq!(laid_out(&rows(&[body], 3, 24)), [3, 24]);
}

/// Two meshes of the game that use other bones of the pose, and a packed model with two parts that do so too.
#[test]
fn a_pose_is_laid_out_for_each_part_that_has_it() {
    let (made, more) = (Body::Made(sheet(12, 0)), Body::Made(sheet(9, 3)));
    let bodies = [made, Body::Packed(packed()), more, Body::Packed(packed())];
    // 20 of the 40 have one part and 20 have two, and with three poses every body comes in each.
    assert_eq!(laid_out(&rows(&bodies, 3, 40)), [3 * (1 + 2 + 1 + 2), 60]);
}

#[test]
fn more_poses_than_have_a_fixed_place() {
    let bodies = [Body::Made(sheet(12, 0)), Body::Made(sheet(9, 3))];
    let [shared, apart] = laid_out(&rows(&bodies, 33, 50));
    assert_eq!([shared, apart], [50, 50]);
    let mut twice = rows(&bodies, 70, 50);
    for actor in &mut twice {
        actor.pose += 20;
    }
    // Poses are numbered as they come, so this many fill the fixed places and go past them.
    let mut many: Vec<_> = rows(&bodies, 70, 70).into_iter().chain(twice).collect();
    // Closer rows, so that all of them are in the picture.
    many.iter_mut().for_each(|a| a.at[1] /= 2);
    assert_eq!(laid_out(&many), [70, 120]);
}

/// The morph of one actor is no part of what others in its pose share: it brings only that one into view.
#[test]
fn a_morph_moves_only_its_own_actor() {
    let body = Body::Packed(packed());
    let mut actors = [-40, 0, 40].map(|x| Actor::new(body.clone(), 1, [x, -75, 0]));
    let mut cap = Capturer::new().unwrap();
    let mut seen = |actors: &[Actor]| {
        let (pixels, stats) = draw(&mut cap, &scene(actors, true));
        let (apart, _) = draw(&mut cap, &scene(actors, false));
        assert!(pixels == apart);
        stats.parts - stats.hidden - 1
    };
    assert_eq!(seen(&actors), 0);
    for lifted in 0..3 {
        actors[lifted].lift = Fx::ONE;
        assert_eq!(seen(&actors), 1, "{lifted}");
        actors[lifted].lift = Fx::ZERO;
    }
}

/// The first in a pose is out of view, so the bones go to the graphics card only for the next one.
#[test]
fn a_pose_that_is_seen_later_is_drawn() {
    let body = Body::Made(sheet(12, 0));
    let mut actors = rows(&[body], 4, 20);
    for i in [0, 1, 2, 5, 6, 9, 16] {
        actors[i].at[0] += 400;
    }
    let [shared, apart] = laid_out(&actors);
    assert!((4..=8).contains(&shared), "{shared}");
    // At least those of the 13 in view.
    assert!((13..=20).contains(&apart), "{apart}");
}

#[test]
fn diagnostic_pictures_share_poses_too() {
    let bodies = [Body::Made(sheet(12, 0)), Body::Packed(packed())];
    let actors = rows(&bodies, 2, 30);
    let mut cap = Capturer::new().unwrap();
    for pass in [
        CapturePass3d::ObjectId,
        CapturePass3d::WorldNormal,
        CapturePass3d::Wireframe,
    ] {
        let mut image = |shared| {
            let list = scene(&actors, shared);
            let image = cap.capture_pass_3d(&list, &DrawList::default(), SIZE, pass);
            image.unwrap().pixels
        };
        assert!(image(true) == image(false), "{pass:?}");
    }
}
