//! Slider drags (Fixed rules 3 and 10), alongside conformance test 29: pressing a slider sets the value under the
//! pointer, and dragging it records `Set` with the value snapped by rule 3, at most once per tick and only when it
//! changes, for the mouse and for a touch. The track is the slider's content box (inside the theme's 8 pixel
//! padding), left edge the minimum, right edge the maximum.

mod support;

use fixed::{Fx, Vec2Fx};
use game::mouse_buttons::LEFT;
use game::session::Session;
use game::{Inputs, UiAction, UiTree};
use locale::{Catalog, Locale};
use support::*;
use ui::{Resolver, Strings, Theme, TouchPhase, UiEnv, UiPointer, UiTouch, UiView, layout};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn at([x, y]: [i32; 2]) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

struct Host {
    session: Session<Showcase>,
    resolver: Resolver,
    view: UiView,
    catalog: Catalog,
}

impl Host {
    fn settings() -> Host {
        let mut session = new_session();
        session.with_state(|s| s.screen = Screen::Settings);
        Host {
            session,
            resolver: Resolver::new(),
            view: UiView::new(),
            catalog: catalog(),
        }
    }

    /// The volume track's left and right ends and a height on it.
    fn track(&self) -> (i32, i32, i32) {
        let tree = UiTree::of::<Showcase>(self.session.state());
        let env = UiEnv::headless();
        let strings = Strings::new(Some(&self.catalog), &env.locale);
        let theme = Theme::default();
        let (laid, _) = layout(&tree, &theme, &env, &strings, &self.view, None);
        let [x, y, w, h] = laid.rect(VOLUME).unwrap().to_px();
        (x + 8, x + w - 8, y + h - 20)
    }

    fn tick(&mut self, pointer: UiPointer, touches: &[UiTouch]) -> Option<UiAction> {
        let tree = UiTree::of::<Showcase>(self.session.state());
        let env = UiEnv::headless();
        let strings = Strings::new(Some(&self.catalog), &env.locale);
        let theme = Theme::default();
        let (laid, _) = layout(&tree, &theme, &env, &strings, &self.view, None);
        let mut inputs = Inputs::default();
        self.resolver.resolve(
            &tree,
            &laid,
            &env,
            &mut self.view,
            pointer,
            touches,
            &[],
            &mut inputs,
        );
        self.session.step(&inputs);
        self.session.record().inputs.last().unwrap().ui
    }

    fn mouse(&mut self, p: [i32; 2], buttons: u8) -> Option<UiAction> {
        let pointer = UiPointer {
            pos: Some(at(p)),
            buttons,
            wheel: 0,
        };
        self.tick(pointer, &[])
    }

    fn touch(&mut self, phase: TouchPhase, p: [i32; 2]) -> Option<UiAction> {
        let t = UiTouch {
            id: 3,
            phase,
            pos: at(p),
        };
        self.tick(UiPointer::default(), &[t])
    }
}

fn set(v: i32) -> Option<UiAction> {
    Some(UiAction::Set(VOLUME, v))
}

#[test]
fn a_mouse_drag_sets_snapped_values_once_per_change() {
    let mut host = Host::settings();
    let (left, right, y) = host.track();
    assert_eq!(right - left, 432);
    let got = vec![
        host.mouse([left, y], LEFT),
        host.mouse([left, y], LEFT),
        host.mouse([left + 162, y], LEFT),
        host.mouse([left + 166, y], LEFT),
        host.mouse([right, y], LEFT),
        host.mouse([right + 200, y - 300], LEFT),
        host.mouse([right + 200, y], 0),
    ];
    let expected = vec![set(0), None, set(24576), None, set(65536), None, None];
    assert_eq!(got, expected);
    assert_eq!(host.session.state().volume, 65536);
}

#[test]
fn half_a_step_rounds_up() {
    let mut host = Host::settings();
    let (left, _, y) = host.track();
    // 27 of 432 pixels is a sixteenth: half of the 8192 step.
    assert_eq!(host.mouse([left + 27, y], LEFT), set(8192));
    assert_eq!(host.mouse([left + 26, y], LEFT), set(0));
}

#[test]
fn a_press_on_the_current_value_records_nothing() {
    let mut host = Host::settings();
    let (left, _, y) = host.track();
    assert_eq!(host.mouse([left + 324, y], LEFT), None, "already 0.75");
    assert_eq!(
        host.mouse([left + 324, y], 0),
        None,
        "a release is not an activation"
    );
}

#[test]
fn a_touch_drag_sets_values_and_is_never_a_tap() {
    let mut host = Host::settings();
    let (left, right, y) = host.track();
    let got = vec![
        host.touch(TouchPhase::Start, [left + 54, y]),
        host.touch(TouchPhase::Move, [right, y]),
        host.tick(UiPointer::default(), &[]),
        host.touch(TouchPhase::End, [right, y]),
    ];
    assert_eq!(got, vec![set(8192), set(65536), None, None]);
}
