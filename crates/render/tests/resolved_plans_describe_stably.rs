//! Conformance test 9 of the render contract: resolved plans and plan summaries describe themselves in stable
//! text, for tests and agents.

use fixed::{Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, Filter, HudResolution, PostPass, PostStage, Quality, RenderPlan,
    Resolution, Scale, TargetDesc, TargetId, Viewport,
};
use game::{Atlas, AtlasSprite, Rgba, SpriteId, View};
use render::capture::describe_plan;
use render::compose::FrameReport;
use render::plan::{BackendKind, DeviceCaps, PlanWarning, resolve};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[AtlasSprite::new("lut", 0, 1)],
};

const CAPS: DeviceCaps = DeviceCaps {
    max_texture_side: 8192,
    float_render: true,
    backend: BackendKind::Metal,
};

fn view(x: &str, y: &str, half: i32) -> View {
    View {
        center: WorldPos::from_units(Fx::parse(x).unwrap(), Fx::parse(y).unwrap()),
        half_height: Fx::from_int(half),
    }
}

/// Split screen with a minimap target, bloom and a CRT finish.
fn split() -> RenderPlan {
    let mut plan = RenderPlan::default();
    let vignette = PostPass::Vignette {
        strength: 128,
        radius: Fx::ratio(3, 4),
        color: Rgba::rgb(0, 0, 0),
    };
    let left = CameraDesc::new(view("-10", "0", 9))
        .viewport(Viewport::LEFT_HALF)
        .ambient(40);
    let right = CameraDesc::new(view("10", "0", 9))
        .viewport(Viewport::RIGHT_HALF)
        .layers(-8..=8)
        .clear(Rgba::rgb(1, 2, 3))
        .post(vignette);
    plan.camera(CameraId(1), right);
    plan.camera(CameraId(0), left);
    plan.target(
        TargetId(1),
        TargetDesc::new([192, 192], view("0", "0", 20)).layers(-8..=0),
    );
    let bloom = PostPass::Bloom {
        threshold: 200,
        intensity: Fx::parse("1.5").unwrap(),
        radius: 4,
    };
    plan.post(PostStage::World, bloom);
    let crt = PostPass::Crt {
        curvature: Fx::ratio(1, 10),
        scanlines: 96,
        mask: 64,
    };
    plan.post(PostStage::Final, crt);
    plan
}

/// A fixed low resolution with a native HUD, a list target and every other kind of pass.
fn retro() -> RenderPlan {
    let mut plan = RenderPlan::default();
    let desc = TargetDesc::new([64, 32], view("5", "-3.5", 4))
        .list()
        .ambient(100)
        .clear(Rgba::rgb(9, 9, 9))
        .filter(Filter::Linear)
        .post(PostPass::Pixelate { cell: 4 });
    plan.target(TargetId(2), desc);
    let grade = PostPass::Grade {
        exposure: Fx::ONE,
        contrast: Fx::parse("1.25").unwrap(),
        saturation: Fx::parse("0.5").unwrap(),
        tint: Rgba::rgb(255, 240, 220),
    };
    plan.post(PostStage::World, grade);
    let lut = PostPass::Lut {
        lut: SpriteId::new(&ATLAS, 0),
        frame: 0,
        strength: 200,
    };
    plan.post(PostStage::World, lut);
    let chromatic = PostPass::Chromatic {
        offset: Fx::parse("1.5").unwrap(),
    };
    plan.post(PostStage::Final, chromatic);
    let ripple = PostPass::Custom {
        shader: "ripple",
        params: [[Fx::ZERO; 4]; 4],
        textures: [None, None],
    };
    plan.post(PostStage::Final, ripple);
    plan.resolution(Resolution::Fixed {
        size: [320, 180],
        scale: Scale::Integer,
        hud: HudResolution::Native,
    });
    plan.quality(Quality::Reduced);
    plan
}

fn described(plan: &RenderPlan, size: [u32; 2]) -> String {
    resolve(plan, size, &CAPS, Quality::Full).0.describe()
}

#[test]
fn resolved_plans_describe_stably() {
    assert_eq!(
        described(&RenderPlan::default(), [1280, 720]),
        "scene 1280x720\n\
         camera (game view): [0 0 1280 720], layers all, ambient game, clear none\n\
         screen: [0 0 1280 720]\n\
         output 1280x720"
    );
    assert_eq!(
        described(&split(), [1280, 720]),
        "scene 1280x720\n\
         target 1: 192x192, layers -8..=0, view (0.00, 0.00) half 20.00, ambient game, clear rgba(0, 0, 0, 0), nearest\n\
         camera 0: [0 0 640 720], view (-10.00, 0.00) half 9.00, layers all, ambient 40, clear none\n\
         camera 1: [640 0 640 720], view (10.00, 0.00) half 9.00, layers -8..=8, ambient game, clear rgba(1, 2, 3, 255)\n\
         post camera 1 #0: vignette strength 128 radius 0.75 color rgba(0, 0, 0, 255) in [640 0 640 720]\n\
         post world #0: bloom threshold 200 intensity 1.50 radius 4 in [0 0 1280 720]\n\
         screen: [0 0 1280 720]\n\
         post final #0: crt curvature 0.10 scanlines 96 mask 64 in [0 0 1280 720]\n\
         output 1280x720"
    );
    assert_eq!(
        described(&retro(), [1366, 768]),
        "scene 320x180\n\
         target 2: 64x32, own list, view (5.00, -3.50) half 4.00, ambient 100, clear rgba(9, 9, 9, 255), linear\n\
         post target 2 #0: pixelate cell 4 in [0 0 64 32]\n\
         camera (game view): [0 0 320 180], layers all, ambient game, clear none\n\
         post world #0: grade exposure 1.00 contrast 1.25 saturation 0.50 tint rgba(255, 240, 220, 255) in [0 0 320 180]\n\
         post world #1: lut \"lut\" frame 0 strength 200 in [0 0 320 180]\n\
         upscale 320x180 integer: [43 24 1280 720]\n\
         screen: [0 0 1365 768]\n\
         post final #0: chromatic offset 1.50 in [0 0 1366 768]\n\
         post final #1: custom \"ripple\" in [0 0 1366 768]\n\
         output 1366x768"
    );
}

#[test]
fn plan_summaries_describe_stably() {
    assert_eq!(
        describe_plan(&RenderPlan::default(), &FrameReport::default()),
        "plan: default"
    );
    let report = FrameReport {
        legacy_path: false,
        warnings: vec![
            PlanWarning::TargetMissing(TargetId(3)),
            PlanWarning::MaterialIgnored {
                material: "flash",
                item: "Rect",
            },
        ],
        fallbacks: vec!["flash".to_string()],
    };
    assert_eq!(
        describe_plan(&split(), &report),
        "plan: cameras 0, 1; targets 1 192x192; world: bloom threshold 200 intensity 1.50 radius 4; \
         final: crt curvature 0.10 scanlines 96 mask 64; \
         warning: target 3 draws nothing: the frame does not render it; \
         warning: material \"flash\" ignored on a Rect; fallback: flash"
    );
    assert_eq!(
        describe_plan(&retro(), &FrameReport::default()),
        "plan: targets 2 64x32; world: grade exposure 1.00 contrast 1.25 saturation 0.50 tint rgba(255, 240, 220, 255), \
         lut \"lut\" frame 0 strength 200; final: chromatic offset 1.50, custom \"ripple\"; \
         resolution 320x180 integer, hud native; quality reduced"
    );
}

#[test]
fn warnings_describe_stably() {
    let w = [
        PlanWarning::CameraDropped(CameraId(4)),
        PlanWarning::TargetDropped(TargetId(8)),
        PlanWarning::PassDropped {
            stage: "camera 2".to_string(),
            index: 4,
        },
        PlanWarning::TargetClamped {
            target: TargetId(1),
            from: [9000, 64],
            to: [4096, 64],
        },
        PlanWarning::TargetNotLower {
            drawn_in: Some(TargetId(2)),
            target: TargetId(5),
        },
        PlanWarning::TargetNotLower {
            drawn_in: None,
            target: TargetId(5),
        },
        PlanWarning::TargetMissing(TargetId(3)),
        PlanWarning::EmptyViewport(CameraId(1)),
        PlanWarning::PoolFull(TargetId(7)),
        PlanWarning::MaterialIgnored {
            material: "dissolve",
            item: "Text",
        },
    ];
    let text: Vec<String> = w.iter().map(ToString::to_string).collect();
    assert_eq!(
        text,
        vec![
            "camera 4 dropped: at most 4 cameras",
            "target 8 dropped: at most 8 targets",
            "camera 2 pass 4 dropped: too many passes",
            "target 1 clamped from 9000x64 to 4096x64",
            "target 5 draws nothing in target 2: only lower ids can be drawn there",
            "target 5 draws nothing: its id is not lower",
            "target 3 draws nothing: the frame does not render it",
            "camera 1 skipped: empty viewport",
            "target 7 dropped: the target pool is full",
            "material \"dissolve\" ignored on a Text",
        ]
    );
}
