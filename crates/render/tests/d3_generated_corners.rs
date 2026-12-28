//! What the renderer works out for a mesh that a game makes: its normals, the way its textures run, and its colours.

use fixed::{Fx, Vec2Fx, Vec3Fx};
use game::Rgba;
use game::d3::MeshData3d;
use render::d3::encode_qtangent_render;
use render::d3::generated_corners::corners;

fn vec3(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

/// A square in the plane `z = 0`, two units wide.
fn square() -> MeshData3d {
    MeshData3d {
        positions: vec![
            vec3(-1, -1, 0),
            vec3(1, -1, 0),
            vec3(1, 1, 0),
            vec3(-1, 1, 0),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..MeshData3d::default()
    }
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|n| n / length)
}

/// Whether two turns packed as four numbers are the same to within rounding.
fn same(a: [i16; 4], b: [i16; 4]) -> bool {
    (0..4).all(|k| (i32::from(a[k]) - i32::from(b[k])).abs() <= 2)
}

#[test]
fn a_shared_corner_gets_the_average_of_its_triangles_and_larger_ones_count_more() {
    let mut data = square();
    let flat = encode_qtangent_render([0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]);
    assert!(corners(&data).iter().all(|c| same(c.qtangent, flat)));
    // A tent whose tip is off to one side.
    let tip = Vec3Fx::new(Fx::ratio(1, 2), Fx::ZERO, Fx::ONE);
    data.positions.push(tip);
    data.indices = vec![0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4];
    // Twice the area of each triangle times its normal, added up by hand.
    let sums = [
        [-2.0, -2.0, 5.0],
        [2.0, -2.0, 3.0],
        [2.0, 2.0, 3.0],
        [-2.0, 2.0, 5.0],
        [0.0, 0.0, 8.0],
    ];
    for (i, (corner, sum)) in corners(&data).iter().zip(sums).enumerate() {
        let wanted = encode_qtangent_render(unit(sum), [0.0, 0.0, 0.0, 1.0]);
        assert!(
            same(corner.qtangent, wanted),
            "corner {i}: {corner:?} {wanted:?}"
        );
    }
}

/// The smallest triangle that there is still has a normal, and one without any area does no harm.
#[test]
fn tiny_and_empty_triangles_have_usable_normals() {
    let step = Fx(1);
    let tiny = MeshData3d {
        positions: vec![
            Vec3Fx::ZERO,
            Vec3Fx::new(step, Fx::ZERO, Fx::ZERO),
            Vec3Fx::new(Fx::ZERO, step, Fx::ZERO),
        ],
        indices: vec![0, 1, 2],
        ..MeshData3d::default()
    };
    let flat = encode_qtangent_render([0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]);
    assert!(corners(&tiny).iter().all(|c| same(c.qtangent, flat)));
    let line = MeshData3d {
        indices: vec![0, 1, 1],
        ..tiny
    };
    let up = encode_qtangent_render([0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
    assert!(corners(&line).iter().all(|c| same(c.qtangent, up)));
}

#[test]
fn textures_run_the_way_of_their_coordinates_also_mirrored() {
    for (turn, tangent) in [
        ([0, 1, 1, 0], [1.0, 0.0, 0.0, 1.0]),
        ([1, 0, 0, 1], [-1.0, 0.0, 0.0, -1.0]),
    ] {
        let rows = [0, 0, 1, 1];
        let uv = |i: usize| Vec2Fx::new(Fx::from_int(turn[i]), Fx::from_int(rows[i]));
        let data = MeshData3d {
            uvs: (0..4).map(uv).collect(),
            ..square()
        };
        let wanted = encode_qtangent_render([0.0, 0.0, 1.0], tangent);
        let found = corners(&data);
        assert!(found.iter().all(|c| same(c.qtangent, wanted)), "{turn:?}");
        assert_eq!(found[2].uv0, [turn[2] as f32, 1.0].map(f32::to_bits));
    }
}

#[test]
fn colours_are_in_linear_light_and_white_when_left_out() {
    let mut data = square();
    assert!(corners(&data).iter().all(|c| c.color == [255; 4]));
    data.colors = vec![Rgba::new(255, 188, 0, 77); 4];
    // 188 is half of the light of 255, and alpha is no light.
    assert_eq!(corners(&data)[3].color, [255, 128, 0, 77]);
}
