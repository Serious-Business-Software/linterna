#![cfg(feature = "d3")]

use game::d3::Primitive3d;
use render::d3::Renderer3d;
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;

#[test]
fn renderer3d_initializes_on_headless_gpu_without_allocating_depth_until_used() {
    let gpu = Gpu::new_headless().unwrap();
    let mut r = Renderer3d::new(&gpu, OFFSCREEN_FORMAT);
    assert!(!r.has_depth_allocation());
    for shape in [
        Primitive3d::Box,
        Primitive3d::Sphere,
        Primitive3d::Capsule {
            half_height: fixed::Fx::ONE,
            radius: fixed::Fx::ONE / fixed::Fx::from_int(2),
        },
        Primitive3d::Cylinder,
        Primitive3d::Cone,
        Primitive3d::Ramp,
        Primitive3d::Plane,
    ] {
        assert!(r.primitive_mesh(&gpu, shape).index_count > 0);
    }
    let _view = r.ensure_depth(&gpu, [320, 180]);
    assert!(r.has_depth_allocation());
}
