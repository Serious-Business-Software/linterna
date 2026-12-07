//! Resolved passes run in the contract's fixed order (Fixed rules 6, 9 and 11), and chains keep their limits.

use fixed::{Fx, WorldPos};
use game::View;
use game::render::{
    CameraDesc, CameraId, HudResolution, PostPass, PostStage, Quality, RenderPlan, Resolution,
    Scale,
};
use render::frame::letterbox;
use render::plan::{BackendKind, DeviceCaps, Owner, Pass, PlanWarning, resolve, upscale};

const CAPS: DeviceCaps = DeviceCaps {
    max_texture_side: 4096,
    float_render: false,
    backend: BackendKind::Gl,
};

fn view() -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    }
}

fn kinds(plan: &RenderPlan, size: [u32; 2]) -> Vec<String> {
    let (resolved, _) = resolve(plan, size, &CAPS, Quality::Full);
    resolved
        .passes()
        .iter()
        .map(|p| match p {
            Pass::Camera { .. } => "camera".to_string(),
            Pass::Post { owner, index, .. } => format!("post {owner:?} {index}"),
            Pass::Screen { rect } => format!("screen {rect:?}"),
            Pass::Upscale { rect, .. } => format!("upscale {rect:?}"),
            Pass::Output { size } => format!("output {size:?}"),
            #[allow(unreachable_patterns)]
            other => format!("{other:?}"),
        })
        .collect()
}

fn fixed(hud: HudResolution) -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.resolution(Resolution::Fixed {
        size: [320, 180],
        scale: Scale::Integer,
        hud,
    });
    plan.post(PostStage::World, PostPass::Pixelate { cell: 2 });
    plan.post(PostStage::Final, PostPass::Pixelate { cell: 3 });
    plan
}

#[test]
fn a_default_plan_is_one_camera_the_screen_and_the_output() {
    let got = kinds(&RenderPlan::default(), [1280, 800]);
    let screen = format!("screen {:?}", letterbox([1280, 800]));
    assert_eq!(
        got,
        vec![
            "camera".to_string(),
            screen,
            "output [1280, 800]".to_string()
        ]
    );
    assert_eq!(letterbox([1280, 800]), [0, 40, 1280, 720]);
}

#[test]
fn a_fixed_hud_draws_into_the_scene_before_the_upscale() {
    let (resolved, _) = resolve(
        &fixed(HudResolution::Fixed),
        [1280, 720],
        &CAPS,
        Quality::Full,
    );
    assert_eq!(resolved.scene(), [320, 180]);
    assert_eq!(
        kinds(&fixed(HudResolution::Fixed), [1280, 720]),
        vec![
            "camera",
            "post World 0",
            "screen [0, 0, 320, 180]",
            "post Final 0",
            "upscale [0, 0, 1280, 720]",
            "output [1280, 720]",
        ]
    );
    assert!(matches!(
        resolved.passes()[0],
        Pass::Camera {
            rect: [0, 0, 320, 180],
            ..
        }
    ));
}

#[test]
fn a_native_hud_draws_after_the_upscale_and_the_final_stage_follows_it() {
    let plan = fixed(HudResolution::Native);
    assert_eq!(
        kinds(&plan, [1366, 768]),
        vec![
            "camera",
            "post World 0",
            "upscale [43, 24, 1280, 720]",
            "screen [0, 0, 1365, 768]",
            "post Final 0",
            "output [1366, 768]",
        ]
    );
    let (resolved, _) = resolve(&plan, [1366, 768], &CAPS, Quality::Full);
    let last = resolved.passes().iter().find(|p| {
        matches!(
            p,
            Pass::Post {
                owner: Owner::Final,
                ..
            }
        )
    });
    assert!(matches!(
        last,
        Some(Pass::Post {
            area: [0, 0, 1366, 768],
            ..
        })
    ));
}

#[test]
fn upscales_take_whole_or_fitted_factors() {
    assert_eq!(
        upscale([320, 180], [1280, 720], Scale::Integer),
        [0, 0, 1280, 720]
    );
    assert_eq!(
        upscale([320, 180], [1366, 768], Scale::Integer),
        [43, 24, 1280, 720]
    );
    assert_eq!(
        upscale([320, 180], [1366, 768], Scale::Fit),
        [0, 0, 1365, 768]
    );
    assert_eq!(
        upscale([320, 180], [1280, 1000], Scale::Fit),
        [0, 140, 1280, 720]
    );
    assert_eq!(
        upscale([320, 180], [200, 100], Scale::Integer),
        [-60, -40, 320, 180]
    );
    assert_eq!(
        upscale([320, 180], [639, 1000], Scale::Integer),
        [159, 410, 320, 180]
    );
}

#[test]
fn cameras_run_in_ascending_id_with_their_own_chains() {
    let mut plan = RenderPlan::default();
    let pass = |cell| PostPass::Pixelate { cell };
    plan.camera(CameraId(3), CameraDesc::new(view()).post(pass(1)));
    plan.camera(
        CameraId(1),
        CameraDesc::new(view()).post(pass(2)).post(pass(3)),
    );
    assert_eq!(
        kinds(&plan, [64, 36]),
        vec![
            "camera",
            "post Camera(CameraId(1)) 0",
            "post Camera(CameraId(1)) 1",
            "camera",
            "post Camera(CameraId(3)) 0",
            "screen [0, 0, 64, 36]",
            "output [64, 36]",
        ]
    );
}

#[test]
fn chains_past_their_limit_drop_the_last_passes() {
    let mut plan = RenderPlan::default();
    let mut cam = CameraDesc::new(view());
    for cell in 0..6 {
        cam = cam.post(PostPass::Pixelate { cell });
    }
    plan.camera(CameraId(0), cam);
    for cell in 0..10 {
        plan.post(PostStage::World, PostPass::Pixelate { cell });
        plan.post(PostStage::Final, PostPass::Pixelate { cell });
    }
    let (resolved, warnings) = resolve(&plan, [64, 36], &CAPS, Quality::Full);
    let dropped = |stage: &str, index| PlanWarning::PassDropped {
        stage: stage.to_string(),
        index,
    };
    assert_eq!(
        warnings,
        vec![
            dropped("camera 0", 4),
            dropped("camera 0", 5),
            dropped("world", 8),
            dropped("world", 9),
            dropped("final", 8),
            dropped("final", 9),
        ]
    );
    let posts = resolved
        .passes()
        .iter()
        .filter(|p| matches!(p, Pass::Post { .. }))
        .count();
    assert_eq!(posts, 4 + 8 + 8);
}
