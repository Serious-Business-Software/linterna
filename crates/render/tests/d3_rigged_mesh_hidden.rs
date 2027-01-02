//! An actor that is far out of view costs no work on its bones. Its mesh still stays on the graphics card for as long as
//! the game draws it, and it is never left out when its bones bring it or its shadow into view.

mod support {
    pub mod crowd;
}

use fixed::{Affine3, QuatFx, Vec3Fx};
use game::d3::{DrawItem3d, DrawList3d, RiggedMesh3d};
use render::capture::Capturer;
use render::d3::generated::GeneratedStats3d;
use support::crowd::{Actor, Body, draw, push, scene, sheet, stage, v};

/// Where nothing in the normal poses of these tests comes into view, in tenths.
const FAR: [i32; 3] = [900, 0, 0];

/// What the graphics card has after a frame, and how many times bones were laid out for it.
fn frame(cap: &mut Capturer, actors: &[Actor]) -> (GeneratedStats3d, u32) {
    let (_, stats) = draw(cap, &scene(actors, true));
    (cap.composer().d3().generated_stats(), stats.poses)
}

/// An actor for each mesh, where the pose of the actor is the number beside it.
fn actors(meshes: &[(&RiggedMesh3d, usize)], at: [i32; 3]) -> Vec<Actor> {
    let actor =
        |&(mesh, pose): &(&RiggedMesh3d, usize)| Actor::new(Body::Made(mesh.clone()), pose, at);
    meshes.iter().map(actor).collect()
}

/// Actors that share a pose, and those that each have their own, go different ways in the renderer.
#[test]
fn hidden_meshes_are_not_uploaded_again() {
    let (a, b) = (sheet(12, 0), sheet(9, 3));
    let own = [(&a, 0), (&b, 1), (&a, 2)];
    let shared = [(&a, 0), (&b, 0), (&a, 0)];
    for (meshes, held, laid_out) in [(&own[..1], 1, 0), (&own, 2, 0), (&shared, 2, 2)] {
        let mut cap = Capturer::new().unwrap();
        let (first, _) = frame(&mut cap, &actors(meshes, [0; 3]));
        assert_eq!((first.meshes, first.uploads), (held, held as u64));
        for n in 0..6 {
            let hidden = frame(&mut cap, &actors(meshes, FAR));
            assert_eq!(hidden, (first, laid_out), "hidden frame {n}");
        }
        let (back, _) = frame(&mut cap, &actors(meshes, [0; 3]));
        assert_eq!(back, first);
    }
}

#[test]
fn meshes_that_are_not_drawn_any_more_are_given_back() {
    let (a, b) = (sheet(12, 0), sheet(9, 3));
    let mut cap = Capturer::new().unwrap();
    frame(&mut cap, &actors(&[(&a, 0), (&b, 1)], [0; 3]));
    for _ in 0..3 {
        frame(&mut cap, &actors(&[(&a, 0)], FAR));
    }
    let (left, laid_out) = frame(&mut cap, &actors(&[(&a, 0)], FAR));
    assert_eq!((left.meshes, laid_out), (1, 0));
}

/// Adds an actor whose six bones all move in the same way.
fn push_moved(list: &mut DrawList3d, mut actor: Actor, id: u32, bone: Affine3) {
    let mut alone = DrawList3d::new();
    actor.pose = id as usize;
    push(&mut alone, &[actor], true);
    let mut item = alone.items()[0].2.clone();
    if let DrawItem3d::RiggedMesh { skin_pose, .. } = &mut item {
        *skin_pose = list.alloc_skin_pose(&[bone; 6]);
    }
    list.push(id, item);
}

/// Draws the list, and again with everything that is out of view, and gives how many actors were seen and laid out.
fn checked(cap: &mut Capturer, list: &DrawList3d) -> [u32; 2] {
    let (pixels, stats) = draw(cap, list);
    cap.composer().d3_mut().draw_unseen(true);
    let (all, _) = draw(cap, list);
    cap.composer().d3_mut().draw_unseen(false);
    assert!(pixels == all);
    [stats.parts - stats.hidden - 1, stats.poses]
}

/// Bones as large as the quick look allows move a corner of the mesh as far to the middle, and away from the camera, as it
/// takes into account. The actors stand around the edge of what it finds in view. Bones past that bring in one from afar.
#[test]
fn bones_can_bring_an_actor_into_view() {
    let mut actor = Actor::new(Body::Made(sheet(12, 0)), 0, [0; 3]);
    let mut cap = Capturer::new().unwrap();
    let (mut seen, mut skipped) = (0, 0);
    for (dx, dy, edge) in [(1, 0, 141), (-1, 0, 141), (0, 1, 108), (0, -1, 108)] {
        // Both x + y + 1 that way, and y - x across it.
        let bone = Affine3 {
            cols: [
                v(-20 * (dx + dy), -20 * (dy + dx), -20),
                v(-20 * (dx - dy), -20 * (dy - dx), -20),
                Vec3Fx::ZERO,
            ],
            translation: v(-20 * dx, -20 * dy, -20),
        };
        for step in -12..6 {
            let mut list = stage();
            actor.at = [dx * (edge + step * 2), dy * (edge + step * 2), 20];
            push_moved(&mut list, actor.clone(), 10, bone);
            let [in_view, laid_out] = checked(&mut cap, &list);
            seen += in_view;
            skipped += 1 - laid_out;
        }
    }
    assert!(seen > 12 && skipped > 12, "{seen} {skipped}");

    let mut list = stage();
    actor.at = FAR;
    let bone = Affine3::from_trs(v(-900, 0, 0), QuatFx::IDENTITY, Vec3Fx::ONE);
    push_moved(&mut list, actor, 10, bone);
    assert_eq!(checked(&mut cap, &list), [1, 1]);
}

/// Out of view between the sun and the wall: the shadow is in the picture. The shadow map reaches as far as the wall for
/// the sake of an actor there.
#[test]
fn the_shadow_of_a_hidden_actor_stays() {
    let mut actor = Actor::new(Body::Made(sheet(12, 0)), 0, [40, 96, 50]);
    let mut cap = Capturer::new().unwrap();
    let mut near = Actor::new(actor.body.clone(), 0, [0, 0, -20]);
    near.casts = true;
    let mut shot = |casts| {
        actor.casts = casts;
        let mut list = stage();
        push_moved(&mut list, near.clone(), 10, Affine3::IDENTITY);
        push_moved(&mut list, actor.clone(), 11, Affine3::IDENTITY);
        let [seen, laid_out] = checked(&mut cap, &list);
        assert_eq!((seen, laid_out), (1, 1 + u32::from(casts)));
        draw(&mut cap, &list).0
    };
    assert!(shot(true) != shot(false));
}
