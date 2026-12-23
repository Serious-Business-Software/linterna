#![cfg(feature = "d3")]

use fixed::Fx;
use game::d3::Primitive3d;
use render_core::mesh3d_gen::{Vertex3d, generate_primitive_mesh};

#[test]
fn all_greybox_primitives_wind_ccw_outward() {
    assert_eq!(std::mem::size_of::<Vertex3d>(), 48);
    let shapes = [
        Primitive3d::Box,
        Primitive3d::Sphere,
        Primitive3d::Capsule {
            half_height: Fx::ratio(1, 2),
            radius: Fx::ratio(1, 4),
        },
        Primitive3d::Cylinder,
        Primitive3d::Cone,
        Primitive3d::Ramp,
        Primitive3d::Plane,
    ];
    for s in shapes {
        let m = generate_primitive_mesh(s);
        assert!(!m.indices.is_empty() && m.indices.len().is_multiple_of(3));
        for v in &m.vertices {
            let n_len = (v.normal[0].powi(2) + v.normal[1].powi(2) + v.normal[2].powi(2)).sqrt();
            let t_len = (v.tangent[0].powi(2) + v.tangent[1].powi(2) + v.tangent[2].powi(2)).sqrt();
            let dot_tn = v.tangent[0] * v.normal[0]
                + v.tangent[1] * v.normal[1]
                + v.tangent[2] * v.normal[2];
            assert!((n_len - 1.0).abs() < 1e-4, "{s:?} non-unit normal");
            assert!((t_len - 1.0).abs() < 1e-4, "{s:?} non-unit tangent");
            assert!(dot_tn.abs() < 1e-4, "{s:?} non-orthogonal tangent");
            assert!((v.tangent[3].abs() - 1.0).abs() < 1e-6);
            assert!(
                (0.0..=1.0).contains(&v.uv[0]) && (0.0..=1.0).contains(&v.uv[1]),
                "{s:?} uv out of [0,1]"
            );
        }
        for tri in m.indices.chunks_exact(3) {
            let [a, b, c] = [
                m.vertices[tri[0] as usize],
                m.vertices[tri[1] as usize],
                m.vertices[tri[2] as usize],
            ];
            let e1 = [
                b.pos[0] - a.pos[0],
                b.pos[1] - a.pos[1],
                b.pos[2] - a.pos[2],
            ];
            let e2 = [
                c.pos[0] - a.pos[0],
                c.pos[1] - a.pos[1],
                c.pos[2] - a.pos[2],
            ];
            let cross = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let avg_n = [
                a.normal[0] + b.normal[0] + c.normal[0],
                a.normal[1] + b.normal[1] + c.normal[1],
                a.normal[2] + b.normal[2] + c.normal[2],
            ];
            assert!(
                cross[0] * avg_n[0] + cross[1] * avg_n[1] + cross[2] * avg_n[2] > 0.0,
                "{s:?} wound CW"
            );
        }
    }

    let tall = generate_primitive_mesh(Primitive3d::Capsule {
        half_height: Fx::from_int(2),
        radius: Fx::ratio(1, 2),
    });
    let max_y = tall
        .vertices
        .iter()
        .map(|v| v.pos[1])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!((max_y - 2.5).abs() < 1e-4, "max_y={max_y}");
}
