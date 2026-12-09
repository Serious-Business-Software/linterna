//! Conformance test 6 of the render contract: targets render in ascending id; inside a target only lower ids can
//! be drawn, so cycles are impossible; cameras and screen items may draw any target the frame renders.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::{Quality, RenderPlan, TargetDesc, TargetId};
use game::{DrawItem, DrawList, Rgba, Space, View};
use render::plan::{BackendKind, DeviceCaps, Pass, PlanWarning, Resolved, items, resolve};

const CAPS: DeviceCaps = DeviceCaps {
    max_texture_side: 8192,
    float_render: true,
    backend: BackendKind::Metal,
};

fn view() -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    }
}

fn drawn(target: u16) -> DrawItem {
    DrawItem::Target {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        target: TargetId(target),
        source: None,
        angle: Angle(0),
        flip_x: false,
        flip_y: false,
        tint: Rgba::rgb(255, 255, 255),
        layer: 0,
    }
}

/// Targets 3 (the game's layers), 1 and 2 (their own lists), declared out of order.
fn plan() -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.target(TargetId(3), TargetDesc::new([32, 32], view()));
    plan.target(TargetId(1), TargetDesc::new([16, 16], view()).list());
    let own = plan.target(TargetId(2), TargetDesc::new([16, 16], view()).list());
    for (id, target) in [1, 2, 3, 5, 0, 1].into_iter().enumerate() {
        own.push(id as u32, false, drawn(target));
    }
    plan
}

fn pass_of(resolved: &Resolved, f: impl Fn(&Pass) -> bool) -> Pass {
    resolved.passes().iter().find(|p| f(p)).cloned().unwrap()
}

fn target_pass(resolved: &Resolved, want: u16) -> Pass {
    pass_of(
        resolved,
        |p| matches!(p, Pass::Target { id, .. } if id.0 == want),
    )
}

#[test]
fn targets_render_in_id_order_and_never_cycle() {
    let plan = plan();
    let (resolved, warnings) = resolve(&plan, [128, 72], &CAPS, Quality::Full);
    assert!(warnings.is_empty(), "{warnings:?}");
    let order: Vec<u16> = resolved
        .passes()
        .iter()
        .filter_map(|p| match p {
            Pass::Target { id, .. } => Some(id.0),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec![1, 2, 3]);
    let first_camera = resolved
        .passes()
        .iter()
        .position(|p| matches!(p, Pass::Camera { .. }));
    let last_target = resolved
        .passes()
        .iter()
        .rposition(|p| matches!(p, Pass::Target { .. }));
    assert!(last_target < first_camera);

    // Inside target 2: target 1 draws (twice); itself, 3 and 5 are not lower; 0 is lower but not rendered.
    let mut warnings = Vec::new();
    let own = &plan.targets()[2].2;
    let kept = items(&resolved, &target_pass(&resolved, 2), own, &mut warnings);
    assert_eq!(kept, vec![0, 5]);
    let not_lower = |t| PlanWarning::TargetNotLower {
        drawn_in: Some(TargetId(2)),
        target: TargetId(t),
    };
    assert_eq!(
        warnings,
        vec![
            not_lower(2),
            not_lower(3),
            not_lower(5),
            PlanWarning::TargetMissing(TargetId(0))
        ]
    );
}

#[test]
fn layer_targets_follow_the_same_rule() {
    let plan = plan();
    let (resolved, _) = resolve(&plan, [128, 72], &CAPS, Quality::Full);
    let mut game = DrawList::default();
    game.push(1, false, drawn(1));
    game.push(2, false, drawn(3));
    game.push(3, false, drawn(4));
    let mut warnings = Vec::new();
    let kept = items(&resolved, &target_pass(&resolved, 3), &game, &mut warnings);
    assert_eq!(kept, vec![0]);
    let not_lower = |t| PlanWarning::TargetNotLower {
        drawn_in: Some(TargetId(3)),
        target: TargetId(t),
    };
    assert_eq!(warnings, vec![not_lower(3), not_lower(4)]);
}

#[test]
fn cameras_and_screen_items_may_name_any_rendered_target() {
    let plan = plan();
    let (resolved, _) = resolve(&plan, [128, 72], &CAPS, Quality::Full);
    let mut game = DrawList::default();
    for (i, t) in [3, 1, 7].into_iter().enumerate() {
        game.push(i as u32, false, drawn(t));
        game.push_in(Space::Screen, 10 + i as u32, false, drawn(t));
    }
    let camera = pass_of(&resolved, |p| matches!(p, Pass::Camera { .. }));
    let screen = pass_of(&resolved, |p| matches!(p, Pass::Screen { .. }));
    let mut warnings = Vec::new();
    assert_eq!(items(&resolved, &camera, &game, &mut warnings), vec![0, 2]);
    assert_eq!(warnings, vec![PlanWarning::TargetMissing(TargetId(7))]);
    warnings.clear();
    assert_eq!(items(&resolved, &screen, &game, &mut warnings), vec![1, 3]);
    assert_eq!(warnings, vec![PlanWarning::TargetMissing(TargetId(7))]);
}

#[test]
fn a_dropped_target_is_missing_when_drawn() {
    let mut plan = RenderPlan::default();
    for id in 0..9 {
        plan.target(TargetId(id), TargetDesc::new([4, 4], view()));
    }
    let (resolved, _) = resolve(&plan, [64, 36], &CAPS, Quality::Full);
    let mut game = DrawList::default();
    game.push(1, false, drawn(8));
    let camera = pass_of(&resolved, |p| matches!(p, Pass::Camera { .. }));
    let mut warnings = Vec::new();
    assert!(items(&resolved, &camera, &game, &mut warnings).is_empty());
    assert_eq!(warnings, vec![PlanWarning::TargetMissing(TargetId(8))]);
}
