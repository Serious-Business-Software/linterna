#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, BillboardMode, Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind,
    Material3d, Pose3d, Primitive3d, Projection3d, Sky3d,
};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawList};
use render::capture::Capturer;
use render::d3::BILLBOARD_3D_WGSL;

fn encode_png(w: u32, h: u32, rgba: &[u8]) -> &'static [u8] {
    let mut buf = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut buf, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(rgba).unwrap();
    }
    Box::leak(buf.into_boxed_slice())
}

fn l_shape_atlas() -> &'static Atlas {
    let mut rgba = vec![0u8; 16 * 16 * 4];
    let mut nrm = vec![0u8; 16 * 16 * 4];
    for y in 0..16 {
        for x in 0..16 {
            let idx = (y * 16 + x) * 4;
            if x < 6 || y >= 10 {
                rgba[idx..idx + 4].copy_from_slice(&[30, 70, 240, 255]);
            }
            nrm[idx..idx + 4].copy_from_slice(&[60, 180, 210, 255]);
        }
    }
    let page0 = encode_png(16, 16, &rgba);
    let page1 = encode_png(16, 16, &nrm);
    let pages: &'static [&'static [u8]] = Box::leak(Box::new([page0, page1]));
    let rects: &'static [AtlasRect] = Box::leak(Box::new([
        AtlasRect::new(0, 0, 0, 16, 16),
        AtlasRect::new(1, 0, 0, 16, 16),
    ]));
    let sprites: &'static [AtlasSprite] = Box::leak(Box::new([
        AtlasSprite::new("l_shape", 0, 1),
        AtlasSprite::new("l_shape#normal", 1, 1),
    ]));
    Box::leak(Box::new(Atlas {
        pages,
        rects,
        sprites,
    }))
}

fn luma(px: [u8; 4]) -> u32 {
    (2126 * u32::from(px[0]) + 7152 * u32::from(px[1]) + 722 * u32::from(px[2])) / 10_000
}

#[test]
fn cutout_billboard_discards_transparent_texels_in_depth_and_shadow() {
    let violations = render::shader::portable_violations(BILLBOARD_3D_WGSL);
    assert!(
        violations.is_empty(),
        "billboard.wgsl violations: {violations:?}"
    );

    let atlas = l_shape_atlas();
    let sprite = atlas.sprite("l_shape").unwrap();
    assert!(atlas.normal_of(sprite).is_some());

    let mut cap = Capturer::new().unwrap();
    let mut list = DrawList3d::default();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(80),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(6)),
        WorldPos3::from_units(Fx::ZERO, Fx::ONE, Fx::ZERO),
        Vec3Fx::Y,
        proj,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Dim),
        ambient_intensity: Fx::ratio(1, 8),
        ..Environment3d::default()
    });
    // White 3D floor at y = 0.
    list.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(16), Fx::ONE, Fx::from_int(16)),
            shape: Primitive3d::Plane,
            material: Material3d::pbr(Color::White),
            cast_shadows: false,
        },
    );
    // Bright yellow 3D wall behind the billboard at z = -3.
    list.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::ZERO, Fx::from_int(2), Fx::from_int(-3)),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(8), Fx::from_int(4), Fx::ONE),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::Yellow),
            cast_shadows: false,
        },
    );
    // L-shaped cutout billboard at (0, 1, 0), size 2x2.
    list.push(
        3,
        DrawItem3d::Billboard {
            pos: WorldPos3::from_units(Fx::ZERO, Fx::ONE, Fx::ZERO),
            size: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
            mode: BillboardMode::CylindricalY,
            sprite,
            frame: 0,
            tint: Color::White,
            alpha_mode: AlphaMode3d::Mask { cutoff: 128 },
            cast_shadows: true,
        },
    );
    // Directional light shining (+0.7, -0.7, -0.3) casts a long L-shaped shadow to the right (+X) onto the floor.
    list.push(
        4,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(7, 10), Fx::ratio(-7, 10), Fx::ratio(-3, 10))
                    .normalize_or_zero(),
            },
            color: Color::White,
            intensity: Fx::from_int(3),
            shadows: true,
        },
    );

    let img = cap
        .capture_3d(&list, &DrawList::default(), [320, 180])
        .unwrap();

    // Bottom-left of the billboard is opaque blue; top-right cutout shows yellow wall.
    let opaque_px = img.pixel(140, 108);
    let cutout_px = img.pixel(172, 74);
    assert!(
        opaque_px[2] > 120 && opaque_px[0] < 80,
        "expected opaque blue sprite, got {opaque_px:?}"
    );
    assert!(
        cutout_px[0] > 110 && cutout_px[1] > 100 && cutout_px[2] < 40,
        "expected yellow wall through cutout corner, got {cutout_px:?}"
    );

    // Shadow check on floor to the right (+X) of the billboard vs bright lit floor in front.
    let img_ref = &img;
    let shadow_min = (110..126)
        .flat_map(|y| (194..225).map(move |x| luma(img_ref.pixel(x, y))))
        .min()
        .unwrap_or(255);
    let lit_floor = luma(img.pixel(100, 140));
    assert!(
        lit_floor >= shadow_min + 45,
        "expected cutout billboard shadow ({shadow_min}) darker than lit floor ({lit_floor})"
    );

    // Verify blended billboard renders cleanly without error.
    let mut blend_list = list;
    blend_list.push(
        5,
        DrawItem3d::Billboard {
            pos: WorldPos3::from_units(Fx::from_int(-2), Fx::ONE, Fx::from_int(1)),
            size: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
            mode: BillboardMode::Spherical,
            sprite,
            frame: 0,
            tint: Color::Rgba(game::Rgba::new(255, 255, 255, 128)),
            alpha_mode: AlphaMode3d::Blend,
            cast_shadows: false,
        },
    );
    let blend_img = cap
        .capture_3d(&blend_list, &DrawList::default(), [320, 180])
        .unwrap();
    assert_eq!([blend_img.width, blend_img.height], [320, 180]);
}
