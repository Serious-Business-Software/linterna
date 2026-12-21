//! What a canvas cannot draw (platform ports contract, PP-4): one scene for each thing, the simpler look worked out
//! by hand, and the frame's report saying so.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{
    MaterialId, MaterialUse, PostPass, PostStage, RenderPlan, TargetDesc, TargetId,
    TransitionShape, WipeFrom,
};
use game::text::{Align, FontId};
use game::{Angle, BlendMode, Color, DrawItem, DrawList, FillShape, Rgba, Space, View};
use port::soft::SoftCanvas;
use port::{Canvas, CanvasRenderer, Renderer, ScreenInfo};
use render_core::game_frame::{FrameReport, GameFrame};
use render_core::plan::PlanWarning;

const RED: Rgba = Rgba::rgb(255, 0, 0);

fn view() -> View {
    View {
        center: WorldPos::default(),
        half_height: Fx::from_int(5),
    }
}

/// A box over the whole 20 by 10 pixel picture.
fn everything(color: Rgba) -> DrawItem {
    DrawItem::Fill {
        center: WorldPos::default(),
        half: Vec2Fx::new(Fx::from_int(10), Fx::from_int(5)),
        shape: FillShape::Rect,
        color,
        layer: 0,
    }
}

/// The middle pixel and the report of `list` on the least a system can be.
fn drawn(list: &DrawList, plan: &RenderPlan) -> ([u8; 3], FrameReport) {
    let mut renderer = CanvasRenderer::new(SoftCanvas::plain());
    renderer.resize(ScreenInfo::new([20, 10]));
    let frame = GameFrame::still(list, plan, view(), Some(Color::White), 255, 0, 60);
    let report = renderer.draw(&frame).unwrap().unwrap();
    let [r, g, b, _] = renderer.read().unwrap().pixel(10, 5);
    ([r, g, b], report)
}

#[test]
fn a_material_draws_its_item_plainly() {
    let mut list = DrawList::default();
    let glow = MaterialUse::new(MaterialId::new("glow"), [Fx::ZERO; 4]);
    list.push_material(Space::World, 1, false, everything(RED), glow);
    let (pixel, report) = drawn(&list, &RenderPlan::default());
    assert_eq!(pixel, [255, 0, 0]);
    let want = ["material drawn plainly on this screen: glow"];
    assert_eq!(report.fallbacks, want);
}

#[test]
fn blend_modes_draw_as_see_through_and_are_named_once() {
    let mut list = DrawList::default();
    for id in 1..4 {
        list.push_blended(
            Space::World,
            id,
            false,
            everything(RED),
            BlendMode::Multiply,
        );
    }
    let (pixel, report) = drawn(&list, &RenderPlan::default());
    assert_eq!(pixel, [255, 0, 0]);
    let want = ["blend mode drawn as see-through on this screen: Multiply"];
    assert_eq!(report.fallbacks, want);
}

#[test]
fn an_item_that_shows_a_target_is_left_out() {
    let mut plan = RenderPlan::default();
    let mirror = TargetId(1);
    let inside = plan.target(mirror, TargetDesc::new([8, 8], view()).list());
    inside.push(1, false, everything(RED));
    let mut list = DrawList::default();
    for id in 1..3 {
        let item = DrawItem::Target {
            center: WorldPos::default(),
            half: Vec2Fx::new(Fx::ONE, Fx::ONE),
            target: mirror,
            source: None,
            angle: Angle::ZERO,
            flip_x: false,
            flip_y: false,
            tint: Rgba::rgb(255, 255, 255),
            layer: 0,
        };
        list.push(id, false, item);
    }
    let (pixel, report) = drawn(&list, &plan);
    assert_eq!(pixel, [255; 3]);
    assert_eq!(report.warnings, [PlanWarning::TargetMissing(mirror)]);
}

#[test]
fn post_passes_do_nothing_and_a_transition_covers_as_a_fade() {
    let mut plan = RenderPlan::default();
    plan.post(PostStage::World, PostPass::Pixelate { cell: 4 });
    let cover = |shape| PostPass::Transition {
        shape,
        coverage: Fx::ratio(1, 2),
        center: [0, 0],
        color: Rgba::rgb(0, 0, 0),
    };
    plan.post(
        PostStage::Final,
        cover(TransitionShape::Wipe(WipeFrom::Left)),
    );
    let (pixel, report) = drawn(&DrawList::default(), &plan);
    // Half of full light.
    assert_eq!(pixel, [188; 3]);
    let want = [
        "post pass not drawn on this screen: pixelate cell 4",
        "transition drawn as a fade on this screen: Wipe(Left)",
    ];
    assert_eq!(report.fallbacks, want);
    let mut plan = RenderPlan::default();
    plan.post(PostStage::Final, cover(TransitionShape::Fade));
    let (pixel, report) = drawn(&DrawList::default(), &plan);
    assert_eq!((pixel, report.fallbacks.len()), ([188; 3], 0));
}

#[test]
fn text_of_no_size_is_reported() {
    let mut list = DrawList::default();
    let item = DrawItem::Text {
        pos: WorldPos::default(),
        text: "hello".into(),
        font: FontId::DEFAULT,
        px: 0,
        color: Color::Black,
        align: Align::Left,
        max_width: None,
        layer: 0,
    };
    list.push(1, false, item);
    let (pixel, report) = drawn(&list, &RenderPlan::default());
    assert_eq!(pixel, [255; 3]);
    assert_eq!(report.fallbacks.len(), 1, "{:?}", report.fallbacks);
}

#[test]
fn a_canvas_says_what_it_has() {
    let mut plain = CanvasRenderer::new(SoftCanvas::plain());
    assert_eq!(plain.features(), port::Features::default());
    assert!(!plain.canvas().blend_modes());
    assert!(
        CanvasRenderer::new(SoftCanvas::new())
            .features()
            .blend_modes
    );
}
