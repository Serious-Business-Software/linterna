//! What the renderer keeps of the meshes that a game makes: all that a frame shows, each uploaded once, and none that
//! the game has stopped drawing.

use fixed::{Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, GeneratedMesh3d, Material3d, MeshData3d,
    Pose3d, Projection3d, Shading3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawItem, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::GeneratedStats3d;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 160];

/// A flat square around a place in the plane `z = 0`, all in tenths of a unit.
fn square([x, y]: [i32; 2], half: i32) -> MeshData3d {
    let corner = |i: i32, j: i32| {
        Vec3Fx::new(
            Fx::ratio(x + i * half, 10),
            Fx::ratio(y + j * half, 10),
            Fx::ZERO,
        )
    };
    MeshData3d {
        positions: vec![corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1)],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..MeshData3d::default()
    }
}

fn made(data: MeshData3d) -> GeneratedMesh3d {
    GeneratedMesh3d::new(data).unwrap()
}

fn item(mesh: &GeneratedMesh3d, color: [u8; 3]) -> DrawItem3d {
    let [r, g, b] = color;
    DrawItem3d::GeneratedMesh {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        mesh: mesh.clone(),
        material: Material3d {
            shading: Shading3d::Unlit,
            ..Material3d::pbr(Color::Rgba(Rgba::new(r, g, b, 255)))
        },
        textures: None,
        cast_shadows: false,
    }
}

/// A camera without perspective that sees 20 by 20 units in front of black, so that a unit is 8 pixels.
fn flat() -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Orthographic {
        half_height: Fx::from_int(10),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    let eye = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(5));
    list.set_camera(Camera3d::look_at(
        eye,
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        projection,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::new(0, 0, 0, 255))),
        tonemap: Tonemap3d::None,
        ..Environment3d::default()
    });
    list
}

fn picture(cap: &mut Capturer, list: &DrawList3d) -> RgbaImage {
    cap.capture_3d(list, &DrawList::default(), SIZE).unwrap()
}

fn stats(cap: &mut Capturer) -> GeneratedStats3d {
    cap.composer().d3().generated_stats()
}

fn near(a: [u8; 4], b: [u8; 3]) -> bool {
    (0..3).all(|k| a[k].abs_diff(b[k]) <= 1)
}

#[test]
fn every_mesh_of_a_frame_is_drawn_however_many() {
    let mut cap = Capturer::new().unwrap();
    for count in [17, 400] {
        let color = |i: i32| [55 + (i % 20) as u8 * 10, 55 + (i / 20) as u8 * 10, 200];
        let mut list = flat();
        for i in 0..count {
            let place = [(i % 20) * 10 - 95, (i / 20) * 10 - 95];
            list.push(i as u32, item(&made(square(place, 4)), color(i)));
        }
        let image = picture(&mut cap, &list);
        for i in 0..count {
            let (x, y) = ((i % 20) * 8 + 4, 159 - ((i / 20) * 8 + 4));
            let found = image.pixel(x as u32, y as u32);
            assert!(near(found, color(i)), "mesh {i} of {count}: {found:?}");
        }
        assert_eq!(stats(&mut cap).meshes, count as usize);
    }
    // The first 17 of the 400 were there already.
    assert_eq!(stats(&mut cap).uploads, 400);
}

#[test]
fn new_numbers_show_at_once_and_old_ones_are_not_sent_again() {
    let mut cap = Capturer::new().unwrap();
    let red = [255, 0, 0];
    let show = |cap: &mut Capturer, mesh: &GeneratedMesh3d| {
        let mut list = flat();
        list.push(1, item(mesh, red));
        let image = picture(cap, &list);
        [-50, 50].map(|x| near(image.pixel((80 + x * 8 / 10) as u32, 80), red))
    };
    let mut mesh = made(square([-50, 0], 10));
    for _ in 0..5 {
        assert_eq!(show(&mut cap, &mesh), [true, false]);
    }
    assert_eq!(stats(&mut cap).uploads, 1);
    // A mesh made again from the same numbers is the same mesh.
    for _ in 0..3 {
        assert_eq!(show(&mut cap, &made(square([-50, 0], 10))), [true, false]);
    }
    assert_eq!(stats(&mut cap).uploads, 1);
    mesh = made(square([50, 0], 10));
    assert_eq!(show(&mut cap, &mesh), [false, true]);
    assert_eq!(stats(&mut cap).uploads, 2);
}

#[test]
fn memory_is_released_soon_after_the_last_draw() {
    let mut cap = Capturer::new().unwrap();
    let mesh = made(square([0, 0], 10));
    let mut shown = flat();
    shown.push(1, item(&mesh, [255; 3]));
    // Without a camera there is nothing to draw, and the renderer returns early.
    let mut blind = DrawList3d::new();
    blind.push(1, item(&mesh, [255; 3]));
    let menu = DrawList3d::default();
    let mut words = DrawList::default();
    words.push(
        1,
        false,
        DrawItem::Rect {
            center: WorldPos::default(),
            half: Vec2Fx::new(Fx::ONE, Fx::ONE),
            color: Color::Red,
        },
    );
    for (name, next) in [("3D", &flat()), ("no camera", &blind), ("2D", &menu)] {
        picture(&mut cap, &shown);
        let held = stats(&mut cap);
        // Four corners of 32 bytes and six indices of 2.
        assert_eq!((held.meshes, held.bytes), (1, 140), "{name}");
        for _ in 0..3 {
            cap.capture_3d(next, &words, SIZE).unwrap();
        }
        let held = stats(&mut cap);
        assert_eq!((held.meshes, held.bytes), (0, 0), "{name}");
    }
    assert_eq!(stats(&mut cap).uploads, 3, "and it can come back");
}

#[test]
fn a_mesh_left_out_of_one_frame_is_still_there() {
    let mut cap = Capturer::new().unwrap();
    let mut shown = flat();
    shown.push(1, item(&made(square([0, 0], 10)), [255; 3]));
    for _ in 0..4 {
        picture(&mut cap, &shown);
        picture(&mut cap, &flat());
    }
    assert_eq!(stats(&mut cap).uploads, 1);
}

#[test]
fn a_mesh_without_triangles_draws_nothing_and_takes_nothing() {
    let mut cap = Capturer::new().unwrap();
    let mut list = flat();
    let bare = picture(&mut cap, &list);
    list.push(1, item(&GeneratedMesh3d::default(), [255; 3]));
    let points = MeshData3d {
        indices: Vec::new(),
        ..square([0, 0], 10)
    };
    list.push(2, item(&made(points), [255; 3]));
    assert_eq!(picture(&mut cap, &list).pixels, bare.pixels);
    assert_eq!(stats(&mut cap), GeneratedStats3d::default());
}

/// Side by side squares, more than 16-bit indices can count, and the last one far from the first.
#[test]
fn a_mesh_can_have_more_corners_than_short_indices_reach() {
    let mut cap = Capturer::new().unwrap();
    for squares in [16_383, 16_384, 20_000] {
        let mut data = MeshData3d::default();
        for i in 0..squares {
            let place = if i + 1 == squares { [50, 50] } else { [-50, 0] };
            let one = square(place, 10);
            let first = data.positions.len() as u32;
            data.positions.extend(one.positions);
            data.indices.extend(one.indices.iter().map(|n| n + first));
        }
        let mut list = flat();
        list.push(1, item(&made(data), [0, 255, 0]));
        let image = picture(&mut cap, &list);
        for (x, y, there) in [(40, 80, true), (120, 40, true), (80, 80, false)] {
            assert_eq!(near(image.pixel(x, y), [0, 255, 0]), there, "{squares}");
        }
    }
}
