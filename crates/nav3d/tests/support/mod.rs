#![allow(dead_code)]

use fixed::{Fx, Vec3Fx};
use geom3d::TriMesh3;
use nav3d::{NavAgent3d, NavMesh3d};

fn push_up_quad(
    verts: &mut Vec<Vec3Fx>,
    tris: &mut Vec<[u32; 3]>,
    x0: Fx,
    x1: Fx,
    z0: Fx,
    z1: Fx,
    y: Fx,
) {
    let base = verts.len() as u32;
    verts.extend([
        Vec3Fx::new(x0, y, z0),
        Vec3Fx::new(x0, y, z1),
        Vec3Fx::new(x1, y, z1),
        Vec3Fx::new(x1, y, z0),
    ]);
    tris.push([base, base + 1, base + 2]);
    tris.push([base, base + 2, base + 3]);
}

fn push_down_quad(
    verts: &mut Vec<Vec3Fx>,
    tris: &mut Vec<[u32; 3]>,
    x0: Fx,
    x1: Fx,
    z0: Fx,
    z1: Fx,
    y: Fx,
) {
    let base = verts.len() as u32;
    verts.extend([
        Vec3Fx::new(x0, y, z0),
        Vec3Fx::new(x1, y, z0),
        Vec3Fx::new(x1, y, z1),
        Vec3Fx::new(x0, y, z1),
    ]);
    tris.push([base, base + 1, base + 2]);
    tris.push([base, base + 2, base + 3]);
}

pub fn two_floor_bridge_and_low_duct_fixture(agent: &NavAgent3d) -> NavMesh3d {
    let (mut verts, mut tris) = (Vec::new(), Vec::new());
    let nx2 = Fx::from_int(-2);
    let px2 = Fx::from_int(2);
    let nz4 = Fx::from_int(-4);
    let pz4 = Fx::from_int(4);
    push_up_quad(&mut verts, &mut tris, nx2, px2, nz4, pz4, Fx::ZERO);
    push_up_quad(&mut verts, &mut tris, nx2, px2, nz4, pz4, Fx::from_int(3));

    let x6 = Fx::from_int(6);
    let x10 = Fx::from_int(10);
    let nz2 = Fx::from_int(-2);
    let pz2 = Fx::from_int(2);
    push_up_quad(&mut verts, &mut tris, x6, x10, nz2, pz2, Fx::ZERO);
    push_down_quad(&mut verts, &mut tris, x6, x10, nz2, pz2, Fx::ratio(6, 5));

    let tri_mesh = TriMesh3::build(verts, tris).expect("bridge and duct trimesh");
    NavMesh3d::from_trimesh(&tri_mesh, agent, &[]).expect("navmesh build")
}

pub fn two_floor_staircase_fixture(agent: &NavAgent3d) -> NavMesh3d {
    let (mut verts, mut tris) = (Vec::new(), Vec::new());
    let nx2 = Fx::from_int(-2);
    let px2 = Fx::from_int(2);
    push_up_quad(
        &mut verts,
        &mut tris,
        nx2,
        px2,
        Fx::from_int(-1),
        Fx::from_int(2),
        Fx::ZERO,
    );
    for step in 1..=10i32 {
        let y = Fx::ratio(step * 3, 10);
        let z1 = Fx::from_int(-1).sub_sat(Fx::ratio((step - 1) * 4, 10));
        let z0 = Fx::from_int(-1).sub_sat(Fx::ratio(step * 4, 10));
        push_up_quad(&mut verts, &mut tris, nx2, px2, z0, z1, y);
    }
    push_up_quad(
        &mut verts,
        &mut tris,
        nx2,
        px2,
        Fx::from_int(-8),
        Fx::from_int(-5),
        Fx::from_int(3),
    );

    let tri_mesh = TriMesh3::build(verts, tris).expect("staircase trimesh");
    NavMesh3d::from_trimesh(&tri_mesh, agent, &[]).expect("navmesh build")
}
