//! A lamp's map stays from one frame to the next while nothing in it changes, and no frame looks any different for it:
//! each picture is compared with one of a renderer that draws every map every time.

mod support {
    pub mod every_kind;
    pub mod lamp_casters;
    pub mod lamps;
    pub mod packed_ball;
}

use fixed::{Fx, Vec3Fx};
use game::DrawList;
use game::d3::{DrawItem3d, DrawList3d, Primitive3d, TileExtrusionSpec};
use game::render::Viewport;
use render::capture::{CapturePass3d, Capturer};
use render::d3::LampShadowStats3d;
use support::every_kind::Things;
use support::lamp_casters::push_flat;
use support::lamps::{SIZE, at, block, camera, draw, grey, point, pose, scene, shadowed, spot};
use support::packed_ball::{BALLS, item};

fn ball(place: [i32; 3]) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: pose(place),
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Sphere,
        material: grey(),
        cast_shadows: true,
    }
}

fn tiles(height: u16) -> DrawItem3d {
    DrawItem3d::TileExtrusion {
        spec: TileExtrusionSpec {
            revision: 1,
            origin: at([10, 0, -10]),
            cols: 1,
            rows: 1,
            cell_size: Fx::ONE,
            step_height: Fx::ONE,
            heights: vec![height],
            materials: vec![grey()],
            cell_materials: vec![0],
        },
        cast_shadows: true,
    }
}

/// A floor and two walls.
fn room() -> Vec<DrawItem3d> {
    vec![
        block([0, -1, 0], [200, 2, 200]),
        block([-60, 20, 0], [2, 40, 120]),
        block([0, 20, -60], [120, 40, 2]),
    ]
}

/// Seen from a place that changes with `step`.
fn seen(step: i32, items: &[DrawItem3d]) -> DrawList3d {
    let eye = [step * 3, 60 + step, 80 - step * 2];
    shadowed(&scene(camera(eye, [0, 5, 0]), items), 8)
}

fn keeping() -> Capturer {
    let mut cap = Capturer::new().unwrap();
    cap.composer().d3_mut().keep_lamp_maps(true);
    cap
}

/// Draws the frames with a renderer that keeps maps, compares each with that of one that does not, and says what was
/// drawn and kept.
fn run(frames: &[DrawList3d]) -> Vec<[u32; 2]> {
    let (mut cap, mut anew) = (keeping(), Capturer::new().unwrap());
    let each = frames.iter().enumerate().map(|(i, list)| {
        let found = draw(&mut cap, list);
        let fresh = draw(&mut anew, list);
        assert!(found.pixels == fresh.pixels, "frame {i} looks different");
        let LampShadowStats3d { drawn, kept, .. } = found.lamps;
        assert_eq!((fresh.lamps.drawn, fresh.lamps.kept), (drawn + kept, 0));
        if drawn == 0 {
            assert_eq!(found.view.shadow_draws, 0);
        }
        [drawn, kept]
    });
    each.collect()
}

#[test]
fn a_still_room_is_drawn_once_while_the_camera_moves() {
    let mut items = room();
    items.extend([ball([10, 10, 0]), ball([-20, 5, 10]), tiles(2)]);
    items.push(point([0, 25, 0], 120));
    items.push(spot([30, 40, 30], [0, 0, 0], 120, 40));
    let frames: Vec<_> = (0..4).map(|step| seen(step, &items)).collect();
    assert_eq!(run(&frames), [[7, 0], [0, 7], [0, 7], [0, 7]]);
    // What is drawn with a detail that the camera picks is drawn again, and only the maps with it.
    items.push(item(BALLS[0], at([20, 8, 20]), Fx::ONE, grey()));
    let frames: Vec<_> = (0..3).map(|step| seen(step, &items)).collect();
    for [drawn, kept] in &run(&frames)[1..] {
        assert!(*drawn > 0 && *kept > 0, "{drawn} drawn, {kept} kept");
    }
}

#[test]
fn only_maps_with_something_that_moved_are_drawn_again() {
    let frame = |step: i32| {
        let mut items = room();
        // Far to the right of the lamp, and so in one of its maps.
        items.push(ball([40, 24 + step % 3, step % 3]));
        items.push(point([0, 25, 0], 120));
        shadowed(&scene(camera([0, 90, 90], [0, 5, 0]), &items), 8)
    };
    let steps = [0, 1, 2, 2, 1, 0, 0, 2, 0];
    let found = run(&steps.map(frame));
    let all = found[0][0];
    for (k, pair) in steps.windows(2).enumerate() {
        let moved = u32::from(pair[0] != pair[1]);
        assert_eq!(found[k + 1], [moved, all - moved], "frame {}", k + 1);
    }
}

#[test]
fn what_comes_goes_or_changes_is_seen_at_once() {
    let things = |more: &[DrawItem3d], lamps: &[DrawItem3d]| {
        let mut items = room();
        items.extend_from_slice(more);
        items.extend_from_slice(lamps);
        seen(0, &items)
    };
    let lamp = point([0, 25, 0], 120);
    let low = point([0, 15, 0], 120);
    let small = point([0, 25, 0], 60);
    let aimed = spot([0, 25, 0], [20, 0, 0], 120, 40);
    let wide = spot([0, 25, 0], [20, 0, 0], 120, 75);
    let other = point([-30, 20, 30], 90);
    let one = ball([20, 8, 0]);
    let mut big = one.clone();
    if let DrawItem3d::Primitive { scale, .. } = &mut big {
        *scale = Vec3Fx::splat(Fx::from_int(2));
    }
    let mut square = one.clone();
    if let DrawItem3d::Primitive { shape, .. } = &mut square {
        *shape = Primitive3d::Box;
    }
    let mut ghost = one.clone();
    if let DrawItem3d::Primitive { cast_shadows, .. } = &mut ghost {
        *cast_shadows = false;
    }
    let with = |more: &[&DrawItem3d], lamps: &[&DrawItem3d]| {
        let own = |all: &[&DrawItem3d]| all.iter().map(|&i| i.clone()).collect::<Vec<_>>();
        things(&own(more), &own(lamps))
    };
    let mut dark = with(&[&one], &[&lamp]);
    dark.set_lamp_shadows(game::d3::LampShadows3d::new(0));
    let mut frames = vec![
        with(&[], &[&lamp]),
        with(&[&one], &[&lamp]),
        with(&[&big], &[&lamp]),
        with(&[&square], &[&lamp]),
        with(&[&ghost], &[&lamp]),
        with(&[&one], &[&lamp]),
        with(&[&one], &[&low]),
        with(&[&one], &[&small]),
        with(&[&one], &[&aimed]),
        with(&[&one], &[&lamp]),
        with(&[&one], &[&wide]),
        with(&[&one], &[&aimed, &lamp]),
        with(&[&one], &[&other, &aimed, &lamp]),
        with(&[&one], &[&other, &lamp]),
        dark,
        with(&[&one], &[&other, &lamp]),
        with(&[&one], &[]),
        with(&[&one], &[&lamp]),
        shadowed(&with(&[&one], &[&lamp]), 2),
        with(&[&one], &[&lamp]),
    ];
    run(&frames);
    frames.reverse();
    run(&frames);
}

#[test]
fn another_ground_with_the_same_number_does_not_cast_the_shadow_of_the_first() {
    let frame = |ground: Option<u16>| {
        let mut items = room();
        items.extend([
            ground.map_or(ball([30, 5, 30]), tiles),
            point([0, 25, 0], 120),
        ]);
        seen(0, &items)
    };
    // A ground that has not been drawn for a while is forgotten, and another may then have its id and its revision.
    let order = [Some(1), Some(1), None, None, None, None, Some(4), Some(4)];
    let found = run(&order.map(frame));
    assert!(found[1][0] == 0 && found[7][0] == 0, "{found:?}");
}

#[test]
fn a_ground_is_told_apart_after_diagnostic_pictures_too() {
    let list = |height| {
        let mut items = room();
        items.extend([tiles(height), point([0, 25, 0], 120)]);
        seen(0, &items)
    };
    let mut cap = keeping();
    draw(&mut cap, &list(1));
    // These forget the ground, and draw no lamps.
    let (other, flat) = (seen(0, &room()), DrawList::default());
    for _ in 0..4 {
        let depth = CapturePass3d::Depth;
        cap.capture_pass_3d(&other, &flat, SIZE, depth).unwrap();
    }
    let found = draw(&mut cap, &list(4));
    let wanted = draw(&mut Capturer::new().unwrap(), &list(4));
    assert!(found.pixels == wanted.pixels);
}

#[test]
fn two_cameras_each_get_their_own_shadows() {
    let frame = |step: i32| {
        let mut items = room();
        items.extend([ball([20 + step / 2, 10, 0]), point([0, 25, 0], 120)]);
        items.push(point([60, 10, 50], 40));
        items.push(spot([-40, 20, 30], [0, 0, 0], 90, 30));
        let eyes = [[-80, 30, 60 + step], [90, 20, 70]];
        let [mut left, mut right] = eyes.map(|eye| camera(eye, [0, 5, 0]));
        (left.viewport, right.viewport) = (Viewport::LEFT_HALF, Viewport::RIGHT_HALF);
        let mut list = shadowed(&scene(left, &items), 8);
        list.add_camera(right);
        list
    };
    run(&[0, 1, 2, 3, 4, 1].map(frame));
}

#[test]
fn what_bones_move_is_drawn_every_time() {
    let things = Things::new();
    let frame = |which: usize| {
        let mut items = room();
        items.push(point([0, 25, 0], 120));
        let mut list = seen(0, &items);
        push_flat(&mut list, &things, (which, 90), ([0, 10, 0], true), false);
        list
    };
    // A shape, a packed model and a skinned one.
    for (which, again) in [(0, 0), (1, 0), (2, 1)] {
        let found = run(&[frame(which), frame(which)]);
        assert_eq!(found[1][0], again, "{which}: {found:?}");
    }
}

#[test]
fn maps_that_come_into_view_are_right() {
    let mut items = room();
    items.extend([ball([40, 20, 0]), ball([-40, 20, 0]), point([0, 25, 0], 60)]);
    // Around in a circle, so that maps are left out for a while and needed again.
    let ways = [
        [90, 0],
        [0, 90],
        [-90, 0],
        [-90, 0],
        [0, -90],
        [90, 0],
        [0, 90],
    ];
    let frames = ways.map(|[x, z]| {
        let eye = [x / 9, 25, z / 9];
        shadowed(&scene(camera(eye, [x, 10, z]), &items), 8)
    });
    let found = run(&frames);
    assert!(found.iter().any(|f| f[1] > 0), "{found:?}");
}
