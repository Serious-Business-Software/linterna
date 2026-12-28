//! The corners of meshes that games make while they run, as the graphics card takes them. What the game leaves out is
//! worked out here: smooth normals, and the way that textures run across the surface.

use super::models::{LINEAR, encode_qtangent_render};
use assets3d::l3d2_types::L3dStaticVertex;
use fixed::{Fx, Vec3Fx};
use game::d3::MeshData3d;

/// A coordinate on its way to the graphics card.
pub(super) fn float(v: Fx) -> f32 {
    v.0 as f32 / 65536.0
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `v` with a length of 1, or `otherwise` when it has no length.
fn unit(v: [f64; 3], otherwise: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    if length > 0.0 {
        v.map(|n| (n / length) as f32)
    } else {
        otherwise
    }
}

fn exact(v: Vec3Fx) -> [f64; 3] {
    [v.x, v.y, v.z].map(|n| f64::from(n.0))
}

/// For each triangle its corners, and the way from the first to each of the others.
fn triangles(data: &MeshData3d) -> impl Iterator<Item = ([usize; 3], [[f64; 3]; 2])> + '_ {
    data.indices.chunks_exact(3).map(|t| {
        let corners = [0, 1, 2].map(|k| t[k] as usize);
        let [a, b, c] = corners.map(|i| exact(data.positions[i]));
        let from_a = |p: [f64; 3]| [0, 1, 2].map(|k| p[k] - a[k]);
        (corners, [from_a(b), from_a(c)])
    })
}

fn add(sum: &mut [f64; 3], v: [f64; 3]) {
    for (s, v) in sum.iter_mut().zip(v) {
        *s += v;
    }
}

/// The normals of the mesh, or smooth ones: the average of the triangles at each position, larger ones counting more.
fn normals(data: &MeshData3d) -> Vec<[f32; 3]> {
    if !data.normals.is_empty() {
        let own = |n: &Vec3Fx| unit(exact(*n), [0.0, 1.0, 0.0]);
        return data.normals.iter().map(own).collect();
    }
    let mut sums = vec![[0.0; 3]; data.positions.len()];
    for (corners, [ab, ac]) in triangles(data) {
        for i in corners {
            add(&mut sums[i], cross(ab, ac));
        }
    }
    let up = [0.0, 1.0, 0.0];
    sums.into_iter().map(|n| unit(n, up)).collect()
}

/// Which way the textures run across the surface at each position, for normal maps, as the packer makes them.
fn tangents(data: &MeshData3d, normals: &[[f32; 3]]) -> Vec<[f32; 4]> {
    if data.uvs.is_empty() {
        return vec![[0.0, 0.0, 0.0, 1.0]; data.positions.len()];
    }
    let mut sums = vec![[[0.0; 3]; 2]; data.positions.len()];
    for (corners, [ab, ac]) in triangles(data) {
        let [a, b, c] = corners.map(|i| [data.uvs[i].x, data.uvs[i].y].map(|n| f64::from(n.0)));
        let ([bu, bv], [cu, cv]) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
        let area = bu * cv - cu * bv;
        if area != 0.0 {
            let mix = |x: f64, y: f64| [0, 1, 2].map(|k| (ab[k] * x + ac[k] * y) / area);
            for i in corners {
                add(&mut sums[i][0], mix(cv, -bv));
                add(&mut sums[i][1], mix(-cu, bu));
            }
        }
    }
    let tangent = |([across, down], n): ([[f64; 3]; 2], &[f32; 3])| {
        let n = n.map(f64::from);
        let along = dot(n, across);
        let [x, y, z] = unit([0, 1, 2].map(|k| across[k] - n[k] * along), [0.0; 3]);
        let mirrored = dot(cross(n, across), down) < 0.0;
        [x, y, z, if mirrored { -1.0 } else { 1.0 }]
    };
    sums.into_iter().zip(normals).map(tangent).collect()
}

/// One vertex for each position of the mesh, its colours in linear light.
pub fn corners(data: &MeshData3d) -> Vec<L3dStaticVertex> {
    let normals = normals(data);
    let tangents = tangents(data, &normals);
    let linear = |v: u8| (LINEAR[usize::from(v)] * 255.0 + 0.5) as u8;
    let vertex = |(i, p): (usize, &Vec3Fx)| L3dStaticVertex {
        pos: [p.x, p.y, p.z].map(|v| float(v).to_bits()),
        qtangent: encode_qtangent_render(normals[i], tangents[i]),
        color: data
            .colors
            .get(i)
            .map_or([255; 4], |c| [linear(c.r), linear(c.g), linear(c.b), c.a]),
        uv0: data
            .uvs
            .get(i)
            .map_or([0; 2], |uv| [uv.x, uv.y].map(|v| float(v).to_bits())),
    };
    data.positions.iter().enumerate().map(vertex).collect()
}
