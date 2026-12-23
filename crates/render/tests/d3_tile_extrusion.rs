#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, HeightFieldSpec, Light3dKind, Material3d,
    Pose3d, Primitive3d, Projection3d, Sky3d, TileExtrusionSpec,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::terrain::{build_height_field_mesh, build_tile_extrusion_mesh};

fn luma(px: [u8; 4]) -> u32 {
    (2126 * u32::from(px[0]) + 7152 * u32::from(px[1]) + 722 * u32::from(px[2])) / 10_000
}

fn check_ccw_and_normals(verts: &[render_core::mesh3d_gen::Vertex3d], indices: &[u32]) {
    for tri in indices.chunks_exact(3) {
        let [a, b, c] = [
            verts[tri[0] as usize],
            verts[tri[1] as usize],
            verts[tri[2] as usize],
        ];
        let ab = [
            b.pos[0] - a.pos[0],
            b.pos[1] - a.pos[1],
            b.pos[2] - a.pos[2],
        ];
        let ac = [
            c.pos[0] - a.pos[0],
            c.pos[1] - a.pos[1],
            c.pos[2] - a.pos[2],
        ];
        let cr = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        let cl = (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
        assert!(cl > 1e-6, "degenerate triangle in terrain mesh");
        for v in [a, b, c] {
            let nl =
                (v.normal[0] * v.normal[0] + v.normal[1] * v.normal[1] + v.normal[2] * v.normal[2])
                    .sqrt();
            assert!((nl - 1.0).abs() < 1e-3, "non-unit normal: {:?}", v.normal);
            let dot = (cr[0] * v.normal[0] + cr[1] * v.normal[1] + cr[2] * v.normal[2]) / cl;
            assert!(dot > 0.5, "inward winding dot={dot} normal={:?}", v.normal);
        }
    }
}

fn stepped_spec(revision: u64, stepped: bool) -> TileExtrusionSpec {
    let mut heights = vec![1u16; 16];
    if stepped {
        for z in 0..2 {
            for x in 0..4 {
                heights[z * 4 + x] = 2;
            }
        }
    }
    TileExtrusionSpec {
        revision,
        origin: WorldPos3::default(),
        cols: 4,
        rows: 4,
        cell_size: Fx::ONE,
        step_height: Fx::ONE,
        heights,
        materials: vec![Material3d::pbr(Color::White)],
        cell_materials: Vec::new(),
    }
}

#[test]
fn tile_extrusion_culls_internal_faces_and_renders_cached_terrain() {
    // 1. Verify internal shared face culling & CCW outward normals.
    let flat = build_tile_extrusion_mesh(&stepped_spec(1, false));
    assert_eq!(
        flat.indices.len(),
        32 * 6,
        "4x4 flat grid = 16 top + 16 perimeter quads"
    );
    check_ccw_and_normals(&flat.vertices, &flat.indices);

    let step = build_tile_extrusion_mesh(&stepped_spec(1, true));
    assert_eq!(
        step.indices.len(),
        36 * 6,
        "4x4 stepped grid = 32 + 4 inner cliff quads"
    );
    check_ccw_and_normals(&step.vertices, &step.indices);

    // 2. Verify HeightField outward normals & CCW winding.
    let mut hf_h = Vec::with_capacity(16);
    for z in 0..4 {
        for x in 0..4 {
            hf_h.push(Fx::ratio(z + x, 2));
        }
    }
    let hf = HeightFieldSpec {
        revision: 1,
        origin: WorldPos3::default(),
        cols: 4,
        rows: 4,
        cell_size: Fx::ONE,
        heights: hf_h,
        material: Material3d::pbr(Color::Green),
    };
    let hf_mesh = build_height_field_mesh(&hf);
    assert_eq!(hf_mesh.indices.len(), 3 * 3 * 6);
    check_ccw_and_normals(&hf_mesh.vertices, &hf_mesh.indices);

    // 3. Render stepped TileExtrusion and verify distinct top vs side shading + GPU cache reuse + 2-frame eviction.
    let mut cap = Capturer::new().unwrap();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(80),
    };
    let cam = Camera3d::look_at(
        WorldPos3::from_units(Fx::from_int(2), Fx::from_int(4), Fx::from_int(7)),
        WorldPos3::from_units(Fx::from_int(2), Fx::ONE, Fx::from_int(2)),
        Vec3Fx::Y,
        proj,
    );
    let make_scene = |rev: u64| {
        let mut list = DrawList3d::default();
        list.set_camera(cam);
        list.set_environment(Environment3d {
            sky: Sky3d::Solid(Color::Dim),
            ambient_intensity: Fx::ratio(1, 8),
            ..Environment3d::default()
        });
        list.push(
            10,
            DrawItem3d::TileExtrusion {
                spec: stepped_spec(rev, true),
                cast_shadows: true,
            },
        );
        list.push(
            11,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ratio(2, 10), -Fx::ONE, Fx::ratio(-2, 10))
                        .normalize_or_zero(),
                },
                color: Color::White,
                intensity: Fx::from_int(3),
                shadows: false,
            },
        );
        list
    };

    let img = cap
        .capture_3d(&make_scene(1), &DrawList::default(), [320, 180])
        .unwrap();
    assert_eq!(cap.composer().d3().terrain.uploads, 1);
    assert_eq!(cap.composer().d3().terrain.entries.len(), 1);

    // Lower plateau top (+Y, z=2..4 -> y_px=104) vs step cliff (+Z, z=2 -> y_px=78).
    let top_luma = luma(img.pixel(160, 104));
    let cliff_luma = luma(img.pixel(160, 78));
    assert!(
        top_luma >= cliff_luma + 25,
        "expected brighter top ({top_luma}) vs cliff side ({cliff_luma})"
    );

    // Unchanged revision reuses buffer without re-uploading.
    cap.capture_3d(&make_scene(1), &DrawList::default(), [320, 180])
        .unwrap();
    assert_eq!(cap.composer().d3().terrain.uploads, 1);

    // Bumped revision uploads once and keeps old revision for 1 frame grace before eviction.
    cap.capture_3d(&make_scene(2), &DrawList::default(), [320, 180])
        .unwrap();
    assert_eq!(cap.composer().d3().terrain.uploads, 2);
    assert_eq!(cap.composer().d3().terrain.entries.len(), 2);

    // HeightField scene without TileExtrusion runs 2 frames -> evicts stale entries after 2 unused frames.
    let mut hf_list = DrawList3d::default();
    hf_list.set_camera(cam);
    hf_list.push(
        20,
        DrawItem3d::HeightField {
            spec: hf,
            cast_shadows: false,
        },
    );
    hf_list.push(
        21,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::ZERO, Fx::from_int(-10), Fx::ZERO),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::White),
            cast_shadows: false,
        },
    );
    let hf_img = cap
        .capture_3d(&hf_list, &DrawList::default(), [320, 180])
        .unwrap();
    assert!(
        luma(hf_img.pixel(160, 90)) > 20,
        "expected rendered height field"
    );
    // Frame after rev 1 had 1 unused frame -> rev 1 now unused for 2 consecutive frames -> evicted (rev 2 + hf remain).
    assert_eq!(cap.composer().d3().terrain.entries.len(), 2);

    // Drop hf & rev 2 for 2 frames (primitive-only scene) -> terrain cache empties completely.
    let mut empty_ter = DrawList3d::default();
    empty_ter.set_camera(cam);
    empty_ter.push(
        30,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::White),
            cast_shadows: false,
        },
    );
    cap.capture_3d(&empty_ter, &DrawList::default(), [320, 180])
        .unwrap();
    cap.capture_3d(&empty_ter, &DrawList::default(), [320, 180])
        .unwrap();
    assert_eq!(cap.composer().d3().terrain.entries.len(), 0);
}
