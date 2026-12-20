//! CL contract test 6: a material returning `i.tint` draws a sprite's custom colour, premultiplied linear, on the
//! plain and the transformed atlas families; and the composed material module, with the families' colour attribute,
//! still validates and translates to GLSL ES 3.00 with at most 8 inter-stage locations. `#3a7f20` is far from every
//! palette entry, so the nearest-palette fallback of the parent cannot pass.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse, RenderPlan, ShaderKind, ShaderSource};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Rgba, Space, SpriteId, View};
use naga::back::glsl;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{Binding, ShaderStage, TypeInner};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::material::family_module;
use render::readback::RgbaImage;
use render::shader::check;

const SIZE: [u32; 2] = [320, 180];
const GREEN: Rgba = Rgba::rgb(0x3a, 0x7f, 0x20);
const G: [u8; 3] = [0x3a, 0x7f, 0x20];
const TINT: &str =
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return i.tint * ln_sprite(i).a;\n}\n";
const SHADERS: &[ShaderSource] = &[ShaderSource::material("tint", TINT)];

/// One white 8 by 8 sprite, in an atlas of its own made once.
fn white() -> SpriteId {
    static WHITE: std::sync::OnceLock<SpriteId> = std::sync::OnceLock::new();
    *WHITE.get_or_init(|| {
        let page = RgbaImage {
            width: 8,
            height: 8,
            pixels: [255; 4].repeat(64),
        };
        let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
        let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
            pages: Box::leak(vec![bytes].into_boxed_slice()),
            rects: Box::leak(vec![AtlasRect::new(0, 0, 0, 8, 8)].into_boxed_slice()),
            sprites: Box::leak(vec![AtlasSprite::new("white", 0, 1)].into_boxed_slice()),
        }));
        atlas.sprite("white").unwrap()
    })
}

fn pos(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn near(p: [u8; 4], want: [u8; 3]) -> bool {
    (0..3).all(|i| p[i].abs_diff(want[i]) <= 3)
}

#[test]
fn a_material_returning_the_tint_draws_the_custom_colour() {
    let half = Vec2Fx::new(Fx::from_int(3), Fx::from_int(3));
    let plain = DrawItem::Sprite {
        center: pos(-6),
        half,
        sprite: white(),
        frame: 0,
        flip_x: false,
        tint: Color::Rgba(GREEN),
        layer: 0,
    };
    let turned = DrawItem::SpriteEx {
        center: pos(6),
        half,
        sprite: white(),
        frame: 0,
        flip_x: false,
        flip_y: false,
        angle: Angle::from_degrees(30),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        tint: Color::Rgba(GREEN),
        layer: 0,
    };
    let mut list = DrawList::default();
    let m = MaterialUse::new(MaterialId::new("tint"), [Fx::ZERO; 4]);
    list.push_material(Space::World, 1, false, plain, m);
    list.push_material(Space::World, 2, false, turned, m);
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    };
    let plan = RenderPlan::default();
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Black), 255, 0, 60);
    let mut capturer = Capturer::with_shaders(SHADERS, None).expect("gpu");
    let (image, report) = capturer.capture_frame(&frame, SIZE).unwrap();
    assert!(report.fallbacks.is_empty(), "{:?}", report.fallbacks);
    assert!(
        near(image.pixel(100, 90), G),
        "atlas family: {:?}",
        image.pixel(100, 90)
    );
    assert!(
        near(image.pixel(220, 90), G),
        "transformed family: {:?}",
        image.pixel(220, 90)
    );
}

#[test]
fn the_families_with_the_colour_attribute_stay_portable() {
    let checked = check(ShaderKind::Material, "tint", TINT).unwrap();
    let source = family_module(&checked.composed);
    let module = naga::front::wgsl::parse_str(&source).unwrap();
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap();
    let options = glsl::Options {
        version: glsl::Version::Embedded {
            version: 300,
            is_webgl: true,
        },
        ..glsl::Options::default()
    };
    for ep in &module.entry_points {
        let pipeline = glsl::PipelineOptions {
            shader_stage: ep.stage,
            entry_point: ep.name.clone(),
            multiview: None,
        };
        let mut out = String::new();
        glsl::Writer::new(
            &mut out,
            &module,
            &info,
            &options,
            &pipeline,
            Default::default(),
        )
        .and_then(|mut w| w.write())
        .unwrap_or_else(|e| panic!("{}: {e}", ep.name));
        if ep.stage == ShaderStage::Vertex {
            let locations = match &module.types[ep.function.result.as_ref().unwrap().ty].inner {
                TypeInner::Struct { members, .. } => members
                    .iter()
                    .filter(|m| matches!(m.binding, Some(Binding::Location { .. })))
                    .count(),
                _ => 0,
            };
            assert!(
                locations <= 8,
                "{}: {locations} inter-stage locations",
                ep.name
            );
        }
    }
    assert!(
        !source.contains("unpack4x8unorm("),
        "the families unpack bytes by hand"
    );
    // The atlas families read the colour word at location 6.
    for name in ["ln_atlas_vs", "ln_transformed_vs"] {
        let ep = module.entry_points.iter().find(|e| e.name == name).unwrap();
        let reads = ep
            .function
            .arguments
            .iter()
            .any(|a| matches!(a.binding, Some(Binding::Location { location: 6, .. })));
        assert!(reads, "{name} reads the colour word at location 6");
    }
}
