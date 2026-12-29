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

#[test]
fn rotated_corridors_have_the_same_ordered_neighbors() {
    let n = 64u32;
    let faces: Vec<_> = (0..n)
        .flat_map(|i| {
            let k = 2 * i;
            [[k, k + 2, k + 1], [k + 1, k + 2, k + 3]]
        })
        .collect();
    let expected: Vec<Vec<u32>> = (0..2 * n)
        .map(|id| {
            [id.checked_sub(1), (id + 1 < 2 * n).then_some(id + 1)]
                .into_iter()
                .flatten()
                .collect()
        })
        .collect();
    for rotate in [false, true] {
        let verts = (0..2 * (n + 1))
            .map(|i| {
                let (x, z) = ((i % 2) as i32, (i / 2) as i32);
                let (x, z) = if rotate { (-z, x) } else { (x, z) };
                Vec3Fx::new(Fx::from_int(x), Fx::ZERO, Fx::from_int(z))
            })
            .collect();
        assert_eq!(adjacency(verts, faces.clone()), expected);
    }
}
