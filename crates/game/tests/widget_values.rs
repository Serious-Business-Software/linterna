//! The structural tree's value types: placement builders, text references and a widget's defaults.

use fixed::{Fx, WorldPos};
use game::WidgetId;
use game::widget::{
    Anchor, Arg, Axis, Frame, Justify, Place, Role, Size, SliderRange, TextRef, Widget, t, t_args,
};

#[test]
fn places_name_a_frame_an_anchor_and_an_offset() {
    let p = Place::screen(Anchor::Center).offset(24, -8);
    assert_eq!(p.frame, Frame::Screen);
    assert_eq!(p.anchor, Anchor::Center);
    assert_eq!(p.offset, [24, -8]);
    assert_eq!(Place::safe(Anchor::Bottom).frame, Frame::Safe);
    assert_eq!(Place::safe(Anchor::Bottom).offset, [0, 0]);
    let at = WorldPos::from_units(Fx::from_int(3), Fx::from_int(-2));
    let w = Place::world(at, Anchor::Left);
    assert_eq!((w.frame, w.anchor), (Frame::World(at), Anchor::Left));
}

#[test]
fn text_refs_are_keys_with_arguments_or_raw_text() {
    assert_eq!(
        t("menu.play"),
        TextRef::Key {
            key: "menu.play",
            args: Vec::new()
        }
    );
    let args = vec![("count", Arg::Int(3)), ("name", Arg::Text("Ada".into()))];
    assert_eq!(
        t_args("bag.count", args.clone()),
        TextRef::Key {
            key: "bag.count",
            args
        }
    );
    assert_eq!(TextRef::from("12"), TextRef::Raw("12".into()));
    assert_eq!(TextRef::from(String::from("x")), TextRef::Raw("x".into()));
}

#[test]
fn a_new_widget_is_enabled_unlimited_and_fits_its_content() {
    let w = Widget::new(Role::Button);
    assert_eq!(w.role, Role::Button);
    assert_eq!((w.id, w.key, w.parent), (None::<WidgetId>, "", None));
    assert!(w.enabled && !w.selected && !w.alternate && !w.wrap);
    assert_eq!((w.width, w.height), (Size::Fit, Size::Fit));
    assert_eq!((w.min, w.max), ([0, 0], [u16::MAX, u16::MAX]));
    assert_eq!((w.padding, w.gap), ([0; 4], 0));
    assert_eq!(
        (w.justify, w.align, w.axis),
        (Justify::Start, Anchor::TopLeft, Axis::Horizontal)
    );
    assert_eq!((w.value, w.tabs, w.max_bytes, w.max_lines), (0, 0, 0, 0));
    assert_eq!(w.nav, [None; 4]);
    assert!(w.label.is_none() && w.place.is_none() && w.range.is_none() && w.slot.is_none());
    let range = SliderRange {
        min: Fx::ZERO,
        max: Fx::ONE,
        step: Fx::from_int(1) / Fx::from_int(4),
    };
    assert_eq!(range.step, Fx(16384));
}
