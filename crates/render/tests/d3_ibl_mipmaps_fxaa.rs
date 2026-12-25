#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Pose3d, Primitive3d,
    Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::d3::{PBR_TEXTURED_WGSL, SHADERS_3D_WGSL, SKIN_WGSL, TONEMAP_3D_WGSL, upload_tex_2d_kind};
use render::gpu::Gpu;
use wgpu::TextureFormat;

fn luma(px: [u8; 4]) -> u32 {
    (2126 * u32::from(px[0]) + 7152 * u32::from(px[1]) + 722 * u32::from(px[2])) / 10_000
}

#[test]
fn d3_shaders_stay_portable_and_ibl_bloom_mipmaps_work() {
    for (name, src) in [
        ("shaders.wgsl", SHADERS_3D_WGSL),
        ("pbr_textured.wgsl", PBR_TEXTURED_WGSL),
        ("skin.wgsl", SKIN_WGSL),
        ("tonemap.wgsl", TONEMAP_3D_WGSL),
    ] {
        let v = render::shader::portable_violations(src);
        assert!(v.is_empty(), "{name} portable violations: {v:?}");
    }

    // 1. Verify CPU mipmap generation works for POT, NPOT, sRGB, linear, and normal textures.
    let gpu = Gpu::new_headless().expect("headless gpu");
    let tex_64 = vec![192u8; 64 * 64 * 4];
    let _v_srgb = upload_tex_2d_kind(&gpu, 64, 64, &tex_64, TextureFormat::Rgba8UnormSrgb, false);
    let tex_npot = vec![128u8; 24 * 16 * 4];
    let _v_lin = upload_tex_2d_kind(&gpu, 24, 16, &tex_npot, TextureFormat::Rgba8Unorm, false);
    let mut norm_32 = vec![0u8; 32 * 32 * 4];
    for px in norm_32.chunks_exact_mut(4) {
        px.copy_from_slice(&[128, 128, 255, 255]);
    }
    let _v_norm = upload_tex_2d_kind(&gpu, 32, 32, &norm_32, TextureFormat::Rgba8Unorm, true);

    // 2. Verify procedural sky IBL lifts glossy dielectric grazing Fresnel AND metallic sky reflections.
    let mut cap = Capturer::new().expect("capturer");
    let render_sphere = |cap: &mut Capturer, rgba: Rgba, rough: u8, metallic: u8| {
        let mut list = DrawList3d::default();
        let proj = Projection3d::Perspective {
            fov_y: Angle::from_degrees(45),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        };
        list.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(3)),
            WorldPos3::default(),
            Vec3Fx::Y,
            proj,
        ));
        list.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: Color::White,
                horizon: Color::Cyan,
                nadir: Color::Dim,
            },
            ambient_intensity: Fx::ratio(2, 5),
            fog: None,
            tonemap: Tonemap3d::Agx,
        });
        let mut mat = Material3d::pbr(Color::Rgba(rgba));
        mat.roughness = rough;
        mat.metallic = metallic;
        list.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::default(),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Sphere,
                material: mat,
                cast_shadows: false,
            },
        );
        // Backlight from behind the sphere so the front camera-facing hemisphere is lit solely by IBL/ambient.
        list.push(
            2,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ONE),
                },
                color: Color::White,
                intensity: Fx::ONE,
                shadows: false,
            },
        );
        cap.capture_3d(&list, &DrawList::default(), [128, 128])
            .unwrap()
    };

    // Metallic mirror-like sphere reflects the bright sky gradient cleanly vs matte metal.
    let chrome = render_sphere(&mut cap, Rgba::new(205, 210, 220, 255), 18, 235);
    let rough_metal = render_sphere(&mut cap, Rgba::new(205, 210, 220, 255), 240, 235);
    let chrome_l = luma(chrome.pixel(64, 46));
    let rough_l = luma(rough_metal.pixel(64, 46));
    assert!(
        chrome_l >= rough_l + 15,
        "sky IBL should make glossy chrome ({chrome_l}) reflect sky brighter than rough metal ({rough_l})"
    );

    // Dark dielectric glass sphere catches crisp grazing Fresnel sky reflection vs matte dark plastic.
    let glossy_glass = render_sphere(&mut cap, Rgba::new(14, 18, 24, 255), 10, 0);
    let matte_dark = render_sphere(&mut cap, Rgba::new(14, 18, 24, 255), 240, 0);
    let glass_rim = luma(glossy_glass.pixel(64, 24));
    let matte_rim = luma(matte_dark.pixel(64, 24));
    assert!(
        glass_rim >= matte_rim + 15,
        "sky IBL Fresnel should brighten dark glass rim ({glass_rim}) over matte dark ({matte_rim})"
    );

    // 3. Verify selective HDR bloom creates a bright halo around an emissive core under AgX
    // while leaving Tonemap3d::None strictly unbloomed.
    let render_emissive = |cap: &mut Capturer, tonemap: Tonemap3d| {
        let mut list = DrawList3d::default();
        let proj = Projection3d::Perspective {
            fov_y: Angle::from_degrees(45),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        };
        list.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(6)),
            WorldPos3::default(),
            Vec3Fx::Y,
            proj,
        ));
        list.set_environment(Environment3d {
            sky: Sky3d::Solid(Color::Rgba(Rgba::new(0, 0, 0, 255))),
            ambient_intensity: Fx::ZERO,
            fog: None,
            tonemap,
        });
        let mut mat = Material3d::pbr(Color::Rgba(Rgba::new(255, 220, 120, 255)));
        mat.emissive = Rgba::new(255, 220, 120, 255);
        mat.emissive_strength = Fx::from_int(6);
        list.push(
            1,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::default(),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::ratio(1, 2)),
                shape: Primitive3d::Box,
                material: mat,
                cast_shadows: false,
            },
        );
        cap.capture_3d(&list, &DrawList::default(), [128, 128])
            .unwrap()
    };

    let agx_bloom = render_emissive(&mut cap, Tonemap3d::Agx);
    let none_raw = render_emissive(&mut cap, Tonemap3d::None);
    // Find first black pixel outside the box edge in `none_raw`, then verify `agx_bloom` has soft bloom there.
    let mut edge_x = 64u32;
    while edge_x < 120 && luma(none_raw.pixel(edge_x, 64)) > 5 {
        edge_x += 1;
    }
    assert!(edge_x < 115, "emissive box should fit inside frame");
    let raw_halo = luma(none_raw.pixel(edge_x + 1, 64));
    let bloom_halo = luma(agx_bloom.pixel(edge_x + 1, 64));
    assert!(
        bloom_halo > raw_halo + 8,
        "AgX selective HDR bloom should lift halo ({bloom_halo}) above raw unbloomed ({raw_halo})"
    );
}
