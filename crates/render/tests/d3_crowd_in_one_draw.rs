//! Parts with bones that come after each other and look the same take one draw, and the picture is the one that a draw for
//! each of them gives.

mod support {
    pub mod crowd;
    pub mod slab;
}

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, Camera3d, DrawItem3d, DrawList3d, Light3dKind, Lighting3d, Material3d, Shading3d,
};
use game::render::Viewport;
use game::{Color, Rgba};
use render::capture::Capturer;
use render::gpu::{Gpu, web_limits};
use support::crowd::{Actor, Body, draw, packed, rows, scene, sheet, stage, v};
use support::slab::{Lamp, Slab, lit_from_behind};
use wgpu::Limits;

/// Draws the list in both ways, checks that all but the number of draws is the same, and gives how many draws less it took.
fn saved(cap: &mut Capturer, list: &DrawList3d) -> u32 {
    let (together, less) = draw(cap, list);
    cap.composer().d3_mut().set_skin_instancing(false);
    let (apart, more) = draw(cap, list);
    cap.composer().d3_mut().set_skin_instancing(true);
    assert!(together == apart);
    let same = |s: render::d3::ViewStats3d| {
        let shadows = (s.shadow_draws, s.shadow_triangles);
        (s.parts, s.hidden, s.triangles, shadows, s.poses)
    };
    assert_eq!(same(less), same(more));
    more.draws - less.draws
}

/// Actors of one mesh in three poses, each turned and stretched in another way.
fn crowd(count: usize) -> Vec<Actor> {
    let mut actors = rows(&[Body::Made(sheet(12, 0))], 3, count);
    for (i, actor) in (0..).zip(&mut actors) {
        actor.scale = v(6 + i * 7 % 9, 6 + i * 5 % 8, 6 + i * 3 % 7);
        actor.casts = i % 2 == 0;
    }
    actors
}

fn lamp(list: &mut DrawList3d) {
    let kind = Light3dKind::Point {
        pos: WorldPos3::ORIGIN.offset(v(-20, 10, 20)),
        range: Fx::from_int(9),
    };
    let lamp = DrawItem3d::Light {
        kind,
        color: Color::Rgba(Rgba::rgb(90, 160, 255)),
        intensity: Fx::from_int(20),
        shadows: false,
    };
    list.push(5, lamp);
}

#[test]
fn a_crowd_of_one_mesh_takes_one_draw() {
    let mut cap = Capturer::new().unwrap();
    for shared in [true, false] {
        assert_eq!(saved(&mut cap, &scene(&crowd(40), shared)), 39);
    }
    let empty = draw(&mut cap, &stage()).0;
    assert!(draw(&mut cap, &scene(&crowd(40), true)).0 != empty);
}

/// One renderer goes between the two sets of shaders, and back to the first.
#[test]
fn a_crowd_under_lamps_takes_one_draw() {
    let mut cap = Capturer::new().unwrap();
    let plain = scene(&crowd(40), true);
    let mut lights = plain.clone();
    lamp(&mut lights);
    lights.set_lighting(Lighting3d::LIGHTS_ONLY);
    let mut near = lights.clone();
    near.set_lighting(Lighting3d::default());
    let lists = [&plain, &lights, &near, &plain];
    let pictures = lists.map(|list| {
        assert_eq!(saved(&mut cap, list), 39);
        draw(&mut cap, list).0
    });
    assert!(pictures[0] != pictures[1] && pictures[1] != pictures[2]);
    assert!(pictures[0] == pictures[3]);
}

/// The buffers start with room for 64 draws and 16 poses, and are replaced when there are more.
#[test]
fn a_crowd_that_grows_and_shrinks() {
    let mut cap = Capturer::new().unwrap();
    for count in [3, 60, 12, 20, 2, 60] {
        let mut actors = crowd(count);
        for (i, actor) in actors.iter_mut().enumerate() {
            actor.pose = i;
        }
        // A second crowd in the same places, so that there are up to 120 draws.
        actors.extend(actors.clone());
        let now = saved(&mut cap, &scene(&actors, true));
        assert_eq!(now as usize, 2 * count - 1);
    }
}

/// Each change of the material of four actors out of twelve makes three runs of one.
#[test]
fn a_run_ends_where_the_look_changes() {
    let looks: [fn(&mut Material3d); 9] = [
        |m| m.base_color = Color::Rgba(Rgba::rgb(40, 120, 220)),
        |m| m.emissive = Rgba::rgb(0, 90, 30),
        |m| {
            m.emissive = Rgba::rgb(0, 90, 30);
            m.emissive_strength = Fx::from_int(3);
        },
        |m| m.metallic = 255,
        |m| m.roughness = 40,
        |m| m.double_sided = false,
        |m| m.shading = Shading3d::Toon,
        |m| m.shading = Shading3d::Unlit,
        |m| m.alpha_mode = AlphaMode3d::Mask { cutoff: 255 },
    ];
    let mut cap = Capturer::new().unwrap();
    for (at, look) in looks.iter().enumerate() {
        let mut actors = crowd(12);
        let before = draw(&mut cap, &scene(&actors, true)).0;
        // Some show their back, which a material with one side leaves out.
        (0..12).step_by(3).for_each(|i| actors[i].degrees += 180);
        let turned = draw(&mut cap, &scene(&actors, true)).0;
        assert!(before != turned);
        actors[4..8].iter_mut().for_each(|a| look(&mut a.material));
        let list = scene(&actors, true);
        assert_eq!(saved(&mut cap, &list), 9, "{at}");
        if at < 8 {
            assert!(draw(&mut cap, &list).0 != turned, "{at}");
        }
    }
}

#[test]
fn a_run_ends_where_the_mesh_changes() {
    let (a, b) = (Body::Made(sheet(12, 0)), Body::Made(sheet(9, 3)));
    let mut actors = crowd(10);
    for (i, actor) in actors.iter_mut().enumerate() {
        actor.body = if i < 3 || i == 6 {
            a.clone()
        } else {
            b.clone()
        };
    }
    // Three, three, one and three.
    let mut cap = Capturer::new().unwrap();
    assert_eq!(saved(&mut cap, &scene(&actors, true)), 2 + 2 + 2);
}

#[test]
fn a_run_ends_where_the_level_changes() {
    let mesh = sheet(12, 0);
    let mut actors = rows(&[Body::Made(mesh.clone())], 2, 9);
    actors[3..6].iter_mut().for_each(|a| a.scale = v(3, 3, 3));
    let mut cap = Capturer::new().unwrap();
    assert_eq!(saved(&mut cap, &scene(&actors, true)), 8);
    let some = mesh.mesh().data().indices[..96].to_vec();
    let levels = vec![(Fx::from_int(120), some)];
    let d3 = cap.composer().d3_mut();
    d3.set_rigged_lods(&mesh, levels).unwrap();
    assert_eq!(saved(&mut cap, &scene(&actors, true)), 6);
}

/// Blended actors go from back to front between other things, each by itself.
#[test]
fn a_crowd_that_can_be_seen_through_takes_a_draw_for_each() {
    let mut actors = crowd(20);
    for actor in &mut actors[..15] {
        actor.material.alpha_mode = AlphaMode3d::Blend;
        actor.material.base_color = Color::Rgba(Rgba::new(220, 120, 60, 120));
    }
    let mut cap = Capturer::new().unwrap();
    assert_eq!(saved(&mut cap, &scene(&actors, true)), 4);
}

/// Of each actor only the part that a morph lifts is in view, so those parts come right after each other. They have
/// vertices of their own.
#[test]
fn morphs_of_different_strength_keep_their_shape() {
    let body = Body::Packed(packed());
    let mut actors = [-40, 0, 40].map(|x| Actor::new(body.clone(), 1, [x, -75, 0]));
    for (actor, lift) in actors.iter_mut().zip([8, 10, 12]) {
        actor.lift = Fx::ratio(lift, 10);
    }
    let mut cap = Capturer::new().unwrap();
    let (_, stats) = draw(&mut cap, &scene(&actors, true));
    assert_eq!(stats.parts - stats.hidden, 1 + 3);
    assert_eq!(saved(&mut cap, &scene(&actors, true)), 0);
}

/// Light that goes into a material has other shaders, with numbers of each actor in them.
#[test]
fn packed_models_join_unless_light_goes_into_them() {
    let mut cap = Capturer::new().unwrap();
    for wax in [false, true] {
        let slab = Slab {
            skinned: true,
            wax,
            ..Slab::THIN
        };
        let item = slab.item(None);
        let mut list = lit_from_behind(item.clone(), Lamp::Point, false);
        for id in 0..4 {
            let mut item = item.clone();
            if let DrawItem3d::SkinnedMesh { pose, scale, .. } = &mut item {
                pose.pos = pose.pos.offset(v(id * 6 - 9, id * 3 - 4, id * 2));
                *scale = Vec3Fx::splat(Fx::ratio(id + 4, 8));
            }
            list.push(10 + id as u32, item);
        }
        assert_eq!(saved(&mut cap, &list), if wax { 0 } else { 4 });
    }
}

/// Each of two cameras has runs of its own.
#[test]
fn cameras_side_by_side() {
    let mut list = scene(&crowd(30), true);
    let mut first = list.cameras()[0];
    let eye = WorldPos3::ORIGIN.offset(v(60, 10, 60));
    let mut other = Camera3d::look_at(eye, WorldPos3::ORIGIN, Vec3Fx::Y, first.projection);
    other.viewport = Viewport::RIGHT_HALF;
    first.viewport = Viewport::LEFT_HALF;
    list.set_camera(first);
    list.add_camera(other);
    let mut cap = Capturer::new().unwrap();
    assert!(saved(&mut cap, &list) > 20);
}

/// A renderer on a device with other limits.
fn limited(change: impl Fn(Limits) -> Limits) -> Capturer {
    let gpu = Gpu::new_headless().unwrap();
    let wanted = wgpu::DeviceDescriptor {
        required_limits: change(gpu.device.limits()),
        ..Default::default()
    };
    let (device, queue) = pollster::block_on(gpu.adapter.request_device(&wanted)).unwrap();
    Capturer::with_gpu(Gpu {
        device,
        queue,
        ..gpu
    })
}

/// A browser with WebGL2 has no storage for shaders, and one buffer of it is not enough.
#[test]
fn a_device_without_storage_takes_a_draw_for_each() {
    let list = scene(&crowd(40), true);
    assert_eq!(saved(&mut limited(|limits| web_limits(&limits)), &list), 0);
    let mut one = limited(|limits| Limits {
        max_storage_buffers_per_shader_stage: 1,
        ..limits
    });
    assert_eq!(saved(&mut one, &list), 0);
}

/// The smallest storage that holds the first buffers, of 64 draws and of 16 poses with 64 bones of 48 bytes, but not the
/// ones after them.
#[test]
fn a_crowd_too_large_for_the_storage_takes_a_draw_for_each() {
    let mut cap = limited(|limits| Limits {
        max_storage_buffer_binding_size: 1 << 16,
        ..limits
    });
    let mut actors = crowd(20);
    assert_eq!(saved(&mut cap, &scene(&actors, true)), 19);
    for (i, actor) in actors.iter_mut().enumerate() {
        actor.pose = i;
    }
    assert_eq!(saved(&mut cap, &scene(&actors, true)), 0);
}
