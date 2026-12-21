//! The canvas renderer (platform ports contract, PP-4) beside the GPU's in the dark: a canvas that can only tint
//! still shows every light where the light buffer puts it, on what lies behind the items too, and leaves the screen's
//! own items in daylight.

mod support;

use fixed::Fx;
use game::render::RenderPlan;
use game::{Color, DrawItem, DrawList, FillShape, OccluderShape, Rgba, ScreenSetup, Space};
use render::compare::diff;
use render::compose::GameFrame;
use support::{BOX, SPLIT, at, pictures, v, view};

fn light(x: i32, y: i32, radius: i32, color: Color, intensity: u8) -> DrawItem {
    DrawItem::Light {
        center: at(x, y),
        radius: Fx::from_int(radius),
        color,
        intensity,
    }
}

/// A floor of tiles with a hole in it, a see-through ball and a panel on the screen.
fn room() -> DrawList {
    let mut list = DrawList::default();
    let mut id = 0;
    for x in -8..=8i32 {
        for y in -5..=5 {
            id += 1;
            if x.abs() < 2 {
                continue;
            }
            let tile = DrawItem::Sprite {
                center: at(x * 20, y * 20),
                half: v(10, 10),
                sprite: if (x + y) % 3 == 0 { BOX } else { SPLIT },
                frame: 0,
                flip_x: false,
                tint: Color::White,
                layer: 0,
            };
            list.push(id, false, tile);
        }
    }
    let fill = |center, half, shape, color| DrawItem::Fill {
        center,
        half,
        shape,
        color,
        layer: 3,
    };
    let ball = Rgba::new(255, 255, 255, 200);
    list.push(
        900,
        false,
        fill(at(60, 30), v(30, 30), FillShape::Ellipse, ball),
    );
    let panel = fill(
        at(200, 60),
        v(150, 30),
        FillShape::Rect,
        Rgba::rgb(240, 240, 240),
    );
    list.push_in(Space::Screen, 901, true, panel);
    list
}

#[test]
fn lights_fall_where_the_light_buffer_puts_them() {
    let mut list = room();
    let blue = Color::Rgba(Rgba::rgb(90, 160, 255));
    list.push(910, false, light(-60, 10, 80, Color::Orange, 255));
    list.push(911, false, light(70, -20, 60, blue, 230));
    list.push(912, false, light(5, 60, 25, Color::White, 255));
    let plan = RenderPlan::default();
    let frame = GameFrame::still(&list, &plan, view(), Some(Color::Gray), 60, 0, 60);
    let ([got, want], notes) = pictures(&frame, ScreenSetup::default());
    let d = diff(&got, &want).unwrap();
    assert!(d.within_4 >= 0.985, "{d:?}");
    assert!(d.mean.iter().all(|m| *m <= 1.0), "{d:?}");
    assert_eq!(notes, ["lights blended between corners on this screen"]);
}

#[test]
fn a_dark_world_without_lights_is_as_dark() {
    let (list, plan) = (room(), RenderPlan::default());
    let frame = GameFrame::still(&list, &plan, view(), Some(Color::Gray), 90, 0, 60);
    let ([got, want], notes) = pictures(&frame, ScreenSetup::default());
    let d = diff(&got, &want).unwrap();
    assert!(d.within_4 >= 0.995, "{d:?}");
    assert!(notes.is_empty());
}

#[test]
fn shadows_are_left_out_and_said_so() {
    let mut list = room();
    let lamp = DrawItem::LightEx {
        center: at(0, 0),
        radius: Fx::from_int(80),
        color: Color::White,
        intensity: 255,
        shadows: true,
    };
    list.push(910, false, lamp);
    let shape = OccluderShape::rect(v(5, 5));
    let origin = at(30, 0);
    list.push(911, false, DrawItem::Occluder { origin, shape });
    let plan = RenderPlan::default();
    let frame = GameFrame::still(&list, &plan, view(), None, 60, 0, 60);
    let (_, notes) = pictures(&frame, ScreenSetup::default());
    let want = [
        "lights blended between corners on this screen",
        "lights cast no shadows on this screen",
    ];
    assert_eq!(notes, want);
}
