use fixed::{Angle, Fx, Vec3Fx};
use geom3d::TriMesh3;
use nav3d::{NavAgent3d, NavMesh3d};

fn adjacency(vertices: Vec<Vec3Fx>, faces: Vec<[u32; 3]>) -> Vec<Vec<u32>> {
    let agent = NavAgent3d {
        radius: Fx::ratio(1, 4),
        height: Fx::ONE,
        max_slope: Angle::from_degrees(45),
        max_step: Fx::ratio(1, 4),
    };
    let mesh = TriMesh3::build(vertices, faces).unwrap();
    NavMesh3d::from_trimesh(&mesh, &agent, &[])
        .unwrap()
        .polys()
        .iter()
        .map(|p| p.neighbors.iter().map(|e| e.to).collect())
        .collect()
}

#[test]
fn interleaved_triangles_keep_pre_sweep_neighbor_order() {
    let vertices = (0..6)
        .map(|i| Vec3Fx::new(Fx::from_int(i % 3), Fx::ZERO, Fx::from_int(i / 3)))
        .collect::<Vec<_>>();
    let mut faces = vec![[1, 4, 2], [0, 3, 1], [4, 5, 2], [3, 4, 1]];
    assert_eq!(
        adjacency(vertices.clone(), faces.clone()),
        [vec![2, 3], vec![3], vec![0], vec![0, 1]]
    );
    faces.reverse();
    assert_eq!(
        adjacency(vertices, faces),
        [vec![2, 3], vec![3], vec![0], vec![0, 1]]
    );
}
#[test]
fn partial_edge_at_exact_tolerance_and_step_is_kept() {
    let gap = Fx::ratio(1, 16);
    let step = Fx::ratio(1, 4);
    let p = |x, y, z| Vec3Fx::new(x, y, Fx::from_int(z));
    let vertices = vec![
        p(gap, step, 1),
        p(gap, step, 2),
        p(Fx::ONE, step, 2),
        p(Fx::ZERO, Fx::ZERO, 3),
        Vec3Fx::ZERO,
        p(Fx::from_int(-1), Fx::ZERO, 0),
    ];
    assert_eq!(
        adjacency(vertices, vec![[0, 1, 2], [3, 4, 5]]),
        [vec![1], vec![0]]
    );
}
