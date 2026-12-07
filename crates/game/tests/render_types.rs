use fixed::Fx;
use game::Rgba;
use game::render::{
    LayerRange, MaterialId, MaterialUse, PostPass, ShaderKind, ShaderSource, TargetId, TextureRef,
    Viewport,
};

const FLASH: MaterialId = MaterialId::new("flash");

#[test]
fn material_ids_compare_by_name() {
    let name = String::from("flash");
    let leaked: &'static str = Box::leak(name.into_boxed_str());
    assert_eq!(MaterialId::new(leaked), FLASH);
    assert_ne!(MaterialId::new("dissolve"), FLASH);
    assert_eq!(FLASH.name(), "flash");
    let used = MaterialUse::new(FLASH, [Fx::ONE, Fx::ZERO, Fx::ZERO, Fx(7)]);
    assert_eq!(used.material, FLASH);
    assert_eq!(used.params[3], Fx(7));
}

#[test]
fn shader_sources_record_their_kind() {
    const M: ShaderSource = ShaderSource::material("flash", "fn material() {}");
    const P: ShaderSource = ShaderSource::post("crt", "fn post() {}");
    assert_eq!(
        (M.name, M.kind, M.wgsl),
        ("flash", ShaderKind::Material, "fn material() {}")
    );
    assert_eq!(
        (P.name, P.kind, P.wgsl),
        ("crt", ShaderKind::Post, "fn post() {}")
    );
}

#[test]
fn named_viewports_split_the_scene() {
    let half = Fx(32768);
    assert_eq!(
        Viewport::FULL,
        Viewport::new(Fx::ZERO, Fx::ZERO, Fx::ONE, Fx::ONE)
    );
    assert_eq!(
        Viewport::LEFT_HALF,
        Viewport::new(Fx::ZERO, Fx::ZERO, half, Fx::ONE)
    );
    assert_eq!(
        Viewport::RIGHT_HALF,
        Viewport::new(half, Fx::ZERO, half, Fx::ONE)
    );
    assert_eq!(
        Viewport::TOP_HALF,
        Viewport::new(Fx::ZERO, Fx::ZERO, Fx::ONE, half)
    );
    assert_eq!(
        Viewport::BOTTOM_HALF,
        Viewport::new(Fx::ZERO, half, Fx::ONE, half)
    );
    assert_eq!(
        Viewport::quadrant(0),
        Viewport::new(Fx::ZERO, Fx::ZERO, half, half)
    );
    assert_eq!(
        Viewport::quadrant(1),
        Viewport::new(half, Fx::ZERO, half, half)
    );
    assert_eq!(
        Viewport::quadrant(2),
        Viewport::new(Fx::ZERO, half, half, half)
    );
    assert_eq!(Viewport::quadrant(3), Viewport::new(half, half, half, half));
}

#[test]
fn viewport_pixels_floor_each_edge() {
    let size = [1279, 719];
    assert_eq!(Viewport::FULL.pixels(size), Some([0, 0, 1279, 719]));
    assert_eq!(Viewport::LEFT_HALF.pixels(size), Some([0, 0, 639, 719]));
    assert_eq!(Viewport::RIGHT_HALF.pixels(size), Some([639, 0, 640, 719]));
    assert_eq!(
        Viewport::BOTTOM_HALF.pixels(size),
        Some([0, 359, 1279, 360])
    );
    // Out of range fractions clamp to the scene; an end past 1 stops at the edge.
    let wide = Viewport::new(Fx(-65536), Fx::ZERO, Fx::from_int(3), Fx::ONE);
    assert_eq!(wide.pixels(size), Some([0, 0, 1279, 719]));
    let past = Viewport::new(Fx(49152), Fx::ZERO, Fx::ONE, Fx::ONE);
    assert_eq!(past.pixels([100, 10]), Some([75, 0, 25, 10]));
    // Empty rectangles are None.
    assert_eq!(Viewport::quadrant(3).pixels([1, 1]), Some([0, 0, 1, 1]));
    assert_eq!(Viewport::quadrant(0).pixels([1, 1]), None);
    assert_eq!(
        Viewport::new(Fx::ZERO, Fx::ZERO, Fx(-5), Fx::ONE).pixels(size),
        None
    );
    assert_eq!(Viewport::FULL.pixels([0, 10]), None);
}

#[test]
fn layer_ranges_are_inclusive() {
    assert_eq!(
        LayerRange::ALL,
        LayerRange {
            min: -128,
            max: 127
        }
    );
    let r: LayerRange = (-8..=0).into();
    assert_eq!(r, LayerRange { min: -8, max: 0 });
    assert!(r.contains(-8) && r.contains(0) && !r.contains(1) && !r.contains(-9));
    assert!(LayerRange::ALL.contains(i8::MIN) && LayerRange::ALL.contains(i8::MAX));
}

#[test]
fn post_passes_are_plain_data() {
    let custom = PostPass::Custom {
        shader: "ripple",
        params: [[Fx::ONE; 4]; 4],
        textures: [Some(TextureRef::Target(TargetId(2))), None],
    };
    assert_eq!(custom.clone(), custom);
    let vignette = PostPass::Vignette {
        strength: 128,
        radius: Fx::ONE,
        color: Rgba::rgb(0, 0, 0),
    };
    assert_ne!(vignette, custom);
}
