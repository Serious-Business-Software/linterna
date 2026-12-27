#![cfg(feature = "d3")]

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, DrawSlice3d, Environment3d, Light3dKind, Material3d, Pose3d,
    Primitive3d, Projection3d, Sky3d, SplatCloudId, SplatPack, SplatRenderMode,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::splat::{GpuSplat3d, SPLAT_SHADOW_WGSL, SPLAT_WGSL, encode_lsplat, parse_lsplat};
use std::sync::OnceLock;

fn build_test_splat_blob() -> &'static SplatPack {
    static PACK: OnceLock<SplatPack> = OnceLock::new();
    PACK.get_or_init(|| {
        let mut splats = Vec::new();
        // Dense oriented crimson-gold sphere of 400 PBR-2DGS splats centered at (0, 1.5, 0), radius 0.85
        let n = 400u32;
        for i in 0..n {
            let fi = i as f32 + 0.5;
            let phi = (1.0 - 2.0 * fi / n as f32).acos();
            let theta = std::f32::consts::PI * (1.0 + 5.0_f32.sqrt()) * fi;
            let nx = phi.sin() * theta.cos();
            let ny = phi.cos();
            let nz = phi.sin() * theta.sin();
            let px = nx * 0.85;
            let py = 1.5 + ny * 0.85;
            let pz = nz * 0.85;

            // Quaternion mapping +Z to (nx, ny, nz)
            let q = if ny.abs() < 0.999 {
                let cx = -ny;
                let cy = nx;
                let cz = 0.0_f32;
                let _ = (cx, cy, cz);
                // Simple shortest-arc quaternion from (0,0,1) to (nx,ny,nz)
                let dot = nz;
                if dot < -0.999 {
                    [1.0, 0.0, 0.0, 0.0]
                } else {
                    let s = ((1.0 + dot) * 2.0).sqrt();
                    let inv = 1.0 / s;
                    [-ny * inv, nx * inv, 0.0, s * 0.5]
                }
            } else {
                let s = ((1.0 + nz) * 2.0).sqrt().max(1e-4);
                [-ny / s, nx / s, 0.0, s * 0.5]
            };
            let ql = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3])
                .sqrt()
                .max(1e-6);
            let rot = [q[0] / ql, q[1] / ql, q[2] / ql, q[3] / ql];

            let rgba = u32::from_le_bytes([220, 120, 45, 245]);
            let pbr = u32::from_le_bytes([110, 20, 240, 0]); // rough=0.43, metal=0.08, ao=0.94
            let bone = u32::from_le_bytes([0, 0, 255, 0]);
            let em_sss = u32::from_le_bytes([0, 0, 0, 30]);

            splats.push(GpuSplat3d {
                pos_soft: [px, py, pz, 0.75],
                scale_em: [0.14, 0.14, 0.04, 0.0],
                rot,
                pbr_skin: [rgba, pbr, bone, em_sss],
            });
        }
        let bytes: &'static [u8] = Box::leak(encode_lsplat(&splats, 1, 1.8).into_boxed_slice());
        let blobs: &'static [&'static [u8]] = Box::leak(vec![bytes].into_boxed_slice());
        SplatPack { blobs }
    })
}

fn render_splat_scene(
    cap: &mut Capturer,
    cast_shadows: bool,
    bone_shift_x: i32,
) -> render::readback::RgbaImage {
    let pack = build_test_splat_blob();
    let mut list = DrawList3d::default();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(48),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(80),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::from_int(3), Fx::from_int(6)),
        WorldPos3::from_units(Fx::ZERO, Fx::ONE, Fx::ZERO),
        Vec3Fx::Y,
        proj,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Gradient {
            zenith: Color::Rgba(Rgba::rgb(60, 100, 160)),
            horizon: Color::Rgba(Rgba::rgb(230, 195, 150)),
            nadir: Color::Rgba(Rgba::rgb(90, 80, 75)),
        },
        ambient_intensity: Fx::ratio(1, 4),
        ..Environment3d::default()
    });
    list.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 3)),
            },
            color: Color::Rgba(Rgba::rgb(255, 235, 200)),
            intensity: Fx::from_int(3),
            shadows: true,
        },
    );
    // Ground plane at y = 0
    list.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(14), Fx::ONE, Fx::from_int(14)),
            shape: Primitive3d::Plane,
            material: Material3d::pbr(Color::Rgba(Rgba::rgb(200, 195, 185))),
            cast_shadows: false,
        },
    );
    let skin_pose = if bone_shift_x != 0 {
        let mut mat = Affine3::IDENTITY;
        mat.translation = Vec3Fx::new(Fx::from_int(bone_shift_x), Fx::ZERO, Fx::ZERO);
        list.alloc_skin_pose(&[mat])
    } else {
        DrawSlice3d::default()
    };
    list.push(
        3,
        DrawItem3d::SplatCloud {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::ONE,
            cloud: SplatCloudId { pack, index: 0 },
            skin_pose,
            tint: Color::White,
            scale_mul: Fx::ONE,
            softness_mul: Fx::ONE,
            mode: SplatRenderMode::Pbr,
            cast_shadows,
        },
    );

    let hud = DrawList::default();
    cap.capture_3d(&list, &hud, [256, 256]).unwrap()
}

#[test]
fn lsplat_roundtrip_and_wgsl_validation() {
    let pack = build_test_splat_blob();
    let parsed = parse_lsplat(pack.blobs[0]).expect("valid .lsplat");
    assert_eq!(parsed.splats.len(), 400);
    assert_eq!(parsed.bone_count, 1);

    for (name, src) in [
        ("splat.wgsl", SPLAT_WGSL),
        ("splat_shadow.wgsl", SPLAT_SHADOW_WGSL),
    ] {
        let module = naga::front::wgsl::parse_str(src)
            .unwrap_or_else(|e| panic!("{name} parse failed: {}", e.emit_to_string(src)));
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .unwrap_or_else(|e| panic!("{name} validation failed: {e}"));
    }
}

#[test]
fn splat_cloud_renders_pbr_casts_shadow_and_deforms_with_skin_pose() {
    let Ok(mut cap) = Capturer::new() else {
        return;
    };
    let with_shadow = render_splat_scene(&mut cap, true, 0);
    let no_shadow = render_splat_scene(&mut cap, false, 0);
    let shifted = render_splat_scene(&mut cap, true, 2);

    // 1. Center pixel hits the warm crimson-gold PBR splat sphere (r > b)
    let px = with_shadow.pixel(128, 112);
    assert!(
        px[0] > px[2] + 35,
        "expected warm PBR splat color near center, got {:?}",
        px
    );

    // 2. Shadow-casting splat cloud darkens floor pixels relative to non-casting pass
    let mut shadow_delta = 0u64;
    for y in 150..230 {
        for x in 40..220 {
            let a = no_shadow.pixel(x, y);
            let b = with_shadow.pixel(x, y);
            let la = u32::from(a[0]) + u32::from(a[1]) + u32::from(a[2]);
            let lb = u32::from(b[0]) + u32::from(b[1]) + u32::from(b[2]);
            if la > lb + 18 {
                shadow_delta += 1;
            }
        }
    }
    assert!(
        shadow_delta > 60,
        "expected splat cloud to cast visible directional shadow onto floor (darkened pixels: {shadow_delta})"
    );

    // 3. Shifting bone 0 by +2m visibly moves the splat cloud
    let mut moved_pixels = 0u64;
    for y in 40..200 {
        for x in 40..220 {
            let a = with_shadow.pixel(x, y);
            let b = shifted.pixel(x, y);
            let diff = a[0].abs_diff(b[0]) as u32
                + a[1].abs_diff(b[1]) as u32
                + a[2].abs_diff(b[2]) as u32;
            if diff > 40 {
                moved_pixels += 1;
            }
        }
    }
    assert!(
        moved_pixels > 500,
        "expected LBS bone translation to move splat cloud visibly (moved pixels: {moved_pixels})"
    );
}
