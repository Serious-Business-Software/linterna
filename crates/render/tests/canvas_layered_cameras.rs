//! Cameras drawn over one another in the dark, as a game does for a backdrop that scrolls more slowly: on a canvas, as
//! with wgpu, the light of the upper camera falls on what the lower one drew and never covers it.

mod support;

use fixed::Fx;
use game::render::{CameraDesc, CameraId, RenderPlan};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, ScreenSetup, Space};
use port::soft::SoftCanvas;
use port::{CanvasRenderer, Renderer, ScreenInfo};
use render::compare::diff;
use render::compose::GameFrame;
use support::{SIZE, at, pictures, v, view};

fn layers(light: Option<DrawItem>) -> (DrawList, RenderPlan) {
    let bar = |x, color, layer| DrawItem::Fill {
        center: at(x, 0),
        half: v(50, 60),
        shape: FillShape::Rect,
        color,
        layer,
    };
    let mut list = support::list(
        Space::World,
        vec![
            bar(-80, Rgba::rgb(230, 200, 90), -5),
            bar(60, Rgba::rgb(90, 200, 230), 5),
        ],
    );
    if let Some(light) = light {
        list.push(50, false, light);
    }
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(1), CameraDesc::new(view()).layers(-9..=-1));
    plan.camera(CameraId(2), CameraDesc::new(view()).layers(0..=9));
    (list, plan)
}

#[test]
fn an_upper_camera_darkens_the_lower_one_and_never_covers_it() {
    let (list, plan) = layers(None);
    let frame = GameFrame::still(&list, &plan, view(), Some(Color::Gray), 120, 0, 60);
    let ([got, want], _) = pictures(&frame, ScreenSetup::default());
    let d = diff(&got, &want).unwrap();
    assert!(d.within_4 >= 0.995, "{d:?}");
}

#[test]
fn a_light_between_cameras_falls_on_both() {
    let light = DrawItem::Light {
        center: at(-20, 0),
        radius: Fx::from_int(90),
        color: Color::White,
        intensity: 255,
    };
    let (list, plan) = layers(Some(light));
    let frame = GameFrame::still(&list, &plan, view(), Some(Color::Gray), 60, 0, 60);
    let ([got, want], _) = pictures(&frame, ScreenSetup::default());
    let d = diff(&got, &want).unwrap();
    // Light blended between corners is a little off, and here it falls on the lower camera's picture twice.
    assert!(d.within_4 >= 0.96, "{d:?}");
    assert!(d.mean.iter().all(|m| *m <= 1.0), "{d:?}");
}

#[test]
fn a_canvas_without_blend_modes_keeps_the_lower_camera_too() {
    let (list, plan) = layers(None);
    let frame = GameFrame::still(&list, &plan, view(), Some(Color::Gray), 120, 0, 60);
    let ([_, want], _) = pictures(&frame, ScreenSetup::default());
    let mut plain = CanvasRenderer::new(SoftCanvas::plain());
    plain.resize(ScreenInfo::new(SIZE));
    plain.draw(&frame).unwrap().unwrap();
    let d = diff(&plain.read().unwrap(), &want).unwrap();
    assert!(d.within_4 >= 0.995, "{d:?}");
}
