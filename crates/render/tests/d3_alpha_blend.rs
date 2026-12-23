#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos3};
use game::d3::{
    AlphaMode3d, BillboardMode, Camera3d, DrawItem3d, DrawList3d, Environment3d, Material3d,
    Pose3d, Primitive3d, Projection3d, Shading3d, Sky3d, Tonemap3d,
};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawList, Rgba, SpriteId};
use render::capture::Capturer;
use render::d3::Renderer3d;
use render::gpu::Gpu;
use std::sync::LazyLock;

fn encode_png(w: u32, h: u32, rgba: &[u8]) -> &'static [u8] {
    let mut buf = Vec::new();
    let mut enc = png::Encoder::new(&mut buf, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
    drop(writer);
    Box::leak(buf.into_boxed_slice())
}

static MULTI_ATLAS: LazyLock<Atlas> = LazyLock::new(|| {
    let page0 = encode_png(16, 16, &vec![0u8; 16 * 16 * 4]);
    let mut page1_rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            if x >= 48 && y >= 48 {
                page1_rgba.extend_from_slice(&[20, 240, 60, 255]);
            } else {
                page1_rgba.extend_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    let page1 = encode_png(64, 64, &page1_rgba);
    let pages: &'static [&'static [u8]] = Box::leak(vec![page0, page1].into_boxed_slice());
    let rects: &'static [AtlasRect] = Box::leak(
        vec![
            AtlasRect::new(0, 0, 0, 16, 16),
            AtlasRect::new(1, 48, 48, 16, 16),
        ]
        .into_boxed_slice(),
    );
    let sprites: &'static [AtlasSprite] = Box::leak(
        vec![
            AtlasSprite::new("p0", 0, 1),
            AtlasSprite::new("p1_corner", 1, 1),
        ]
        .into_boxed_slice(),
    );
    Atlas {
        pages,
        rects,
        sprites,
    }
});

static EMPTY_ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[],
};

fn pixel(img: &render::readback::RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [
        img.pixels[i],
        img.pixels[i + 1],
        img.pixels[i + 2],
        img.pixels[i + 3],
    ]
}

#[test]
fn alpha_blend_primitives_blend_with_depth_test_without_occluding() {
    let mut list_3d = DrawList3d::new();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list_3d.set_camera(Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(5)),
        WorldPos3::default(),
        Vec3Fx::Y,
        proj,
    ));
    list_3d.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ambient_intensity: Fx::ONE,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    // Opaque blue backdrop behind everything.
    list_3d.push(
        1,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-2)),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::new(Fx::from_int(5), Fx::from_int(5), Fx::ONE),
            shape: Primitive3d::Box,
            material: Material3d {
                shading: Shading3d::Unlit,
                ..Material3d::pbr(Color::Rgba(Rgba::new(0, 60, 240, 255)))
            },
            cast_shadows: false,
        },
    );
    // Translucent red sphere at z = 0 over the blue backdrop.
    list_3d.push(
        2,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::default(),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::splat(Fx::from_int(2)),
            shape: Primitive3d::Sphere,
            material: Material3d {
                shading: Shading3d::Unlit,
                alpha_mode: AlphaMode3d::Blend,
                ..Material3d::pbr(Color::Rgba(Rgba::new(240, 20, 0, 128)))
            },
            cast_shadows: false,
        },
    );
    // Small opaque green box in front at z = 2.5 should still occlude the center.
    list_3d.push(
        3,
        DrawItem3d::Primitive {
            pose: Pose3d {
                pos: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::ratio(5, 2)),
                rot: QuatFx::IDENTITY,
            },
            scale: Vec3Fx::splat(Fx::ratio(2, 5)),
            shape: Primitive3d::Box,
            material: Material3d {
                shading: Shading3d::Unlit,
                ..Material3d::pbr(Color::Rgba(Rgba::new(0, 230, 30, 255)))
            },
            cast_shadows: false,
        },
    );

    let mut cap = Capturer::with_shaders(&[], None).expect("headless capturer");
    let img = cap
        .capture_3d(&list_3d, &DrawList::default(), [320, 180])
        .expect("capture");

    let blended = pixel(&img, 160, 64);
    assert!(
        blended[0] > 70 && blended[2] > 70,
        "expected translucent red blended over blue backdrop at (160,64), got {blended:?}"
    );
    let front_occluder = pixel(&img, 160, 90);
    assert!(
        front_occluder[1] > 180 && front_occluder[0] < 40,
        "expected opaque green front box at center (160,90), got {front_occluder:?}"
    );
}

#[test]
fn ensure_atlas_handles_mixed_page_sizes_and_empty_atlas() {
    let gpu = Gpu::new_headless().expect("headless gpu");
    let mut r3d = Renderer3d::new(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb);

    // Empty/invalid atlas should fall back to [1, 1] rather than panicking.
    assert_eq!(r3d.ensure_atlas(&gpu, &EMPTY_ATLAS), [1, 1]);

    // Multi-page atlas where page 0 is 16x16 and page 1 is 64x64 must report max [64, 64].
    assert_eq!(r3d.ensure_atlas(&gpu, &MULTI_ATLAS), [64, 64]);

    let mut list_3d = DrawList3d::new();
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list_3d.set_camera(Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(3)),
        WorldPos3::default(),
        Vec3Fx::Y,
        proj,
    ));
    list_3d.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ambient_intensity: Fx::ONE,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list_3d.push(
        1,
        DrawItem3d::Billboard {
            pos: WorldPos3::default(),
            size: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
            mode: BillboardMode::Fixed(QuatFx::IDENTITY),
            sprite: SpriteId::new(&MULTI_ATLAS, 1),
            frame: 0,
            tint: Color::White,
            alpha_mode: AlphaMode3d::Opaque,
            cast_shadows: false,
        },
    );
    let mut cap = Capturer::with_shaders(&[], None).expect("headless capturer");
    let img = cap
        .capture_3d(&list_3d, &DrawList::default(), [160, 160])
        .expect("capture");
    let center = pixel(&img, 80, 80);
    assert!(
        center[1] > 120 && center[0] < 80,
        "expected green subrect from 64x64 page 1, got {center:?}"
    );
}
