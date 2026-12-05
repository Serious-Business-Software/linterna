//! Boxes are drawn as a dark border with a smaller fill on top, both turned with the body, so touching boxes in a
//! stack stay distinct and a tumbling box visibly rotates.

use game::{Color, DrawItem, DrawList, Game, Inputs, TickCtx};
use physics::BodyId;
use playground::{Playground, PlaygroundConfig, PlaygroundState, Scene};

fn run(scene: Scene, ticks: u32) -> PlaygroundState {
    let config = PlaygroundConfig {
        scene,
        ..PlaygroundConfig::default()
    };
    let mut state = Playground::init(&config, 9).unwrap();
    for tick in 0..ticks {
        let mut ctx = TickCtx::new(9, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
}

fn turned_rects(
    out: &DrawList,
    at: physics::WorldPos,
) -> Vec<(fixed::Angle, fixed::Vec2Fx, Color)> {
    out.items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::RectEx {
                center,
                half,
                angle,
                color,
                ..
            } if *center == at => Some((*angle, *half, *color)),
            _ => None,
        })
        .collect()
}

fn check_boxes(scene: Scene, ids: std::ops::RangeInclusive<u64>, ticks: u32) {
    let state = run(scene, ticks);
    let mut out = DrawList::default();
    Playground::draw(&state, &mut out);
    for id in ids {
        let body = state.world.body(BodyId(id)).unwrap();
        let rects = turned_rects(&out, body.pose.position);
        assert_eq!(rects.len(), 2, "{scene:?} box {id}: {rects:?}");
        let (border, fill) = (rects[0], rects[1]);
        assert_eq!(border.2, Color::Black, "{scene:?} box {id} border colour");
        assert_ne!(fill.2, Color::Black, "{scene:?} box {id} fill colour");
        assert!(
            fill.1.x < border.1.x && fill.1.y < border.1.y,
            "{scene:?} box {id} fill is not inside the border"
        );
        for (angle, _, _) in rects {
            assert_eq!(
                angle.0, body.pose.rotation.0,
                "{scene:?} box {id} is not drawn at its rotation"
            );
        }
    }
}

#[test]
fn stack_boxes_have_borders_and_turn_with_their_bodies() {
    check_boxes(Scene::Stack, 2..=7, 300);
}

#[test]
fn slide_boxes_have_borders_and_turn_with_their_bodies() {
    check_boxes(Scene::Slide, 3..=5, 200);
}
