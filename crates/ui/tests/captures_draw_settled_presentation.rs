//! Conformance test 36 of the UI toolkit contract (Fixed rule 18): captures draw `UiView::settled`, so a capture
//! taken while a widget is hovered or pressed, mid-tween, mid-drag with a tooltip showing, while text is being
//! edited, or with a list scrolled away is byte for byte the capture of a fresh view, on the software adapter at
//! 1280 by 720 and 640 by 360; and the settled view scrolls a list just far enough to show its focused row whole.

mod support;

use fixed::{Fx, Vec2Fx};
use game::mouse_buttons::LEFT;
use game::session::Session;
use game::widget::{Anchor, Place, Size, ui_tick};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiAction, UiState, UiTree, View,
    WidgetId,
};
use locale::{Catalog, Locale};
use render::capture::Capturer;
use serde::Serialize;
use support::*;
use ui::{
    Layout, Resolver, Strings, TextEvent, Theme, TouchPhase, UiEnv, UiPointer, UiTouch, UiView,
    draw, layout,
};

const SIZES: [[u32; 2]; 2] = [[1280, 720], [640, 360]];

fn at(p: [i32; 2]) -> Vec2Fx {
    Vec2Fx::new(Fx(p[0] << 16), Fx(p[1] << 16))
}

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

/// A game, a resolver and a view, with everything a capture reads.
struct Host<G: Game> {
    session: Session<G>,
    resolver: Resolver,
    view: UiView,
    catalog: Catalog,
    env: UiEnv,
}

impl<G: Game> Host<G> {
    fn new(session: Session<G>) -> Host<G> {
        Host {
            session,
            resolver: Resolver::new(),
            view: UiView::new(),
            catalog: catalog(),
            env: UiEnv::headless(),
        }
    }

    fn laid(&self, view: &UiView) -> (UiTree, Layout) {
        let tree = UiTree::of::<G>(self.session.state());
        let strings = Strings::new(Some(&self.catalog), &self.env.locale);
        let camera = G::view(self.session.state());
        let theme = Theme::default();
        let (out, _) = layout(&tree, &theme, &self.env, &strings, view, Some(&camera));
        (tree, out)
    }

    fn tick(
        &mut self,
        pointer: UiPointer,
        touches: &[UiTouch],
        text: &[TextEvent],
        ui: Option<UiAction>,
    ) {
        let (tree, out) = self.laid(&self.view);
        let mut inputs = Inputs {
            ui,
            ..Inputs::default()
        };
        let (env, view) = (&self.env, &mut self.view);
        self.resolver
            .resolve(&tree, &out, env, view, pointer, touches, text, &mut inputs);
        self.session.step(&inputs);
    }

    fn mouse(&mut self, p: [i32; 2], buttons: u8, wheel: i16) {
        let pointer = UiPointer {
            pos: Some(at(p)),
            buttons,
            wheel,
        };
        self.tick(pointer, &[], &[], None);
    }

    fn centre(&self, id: WidgetId) -> [i32; 2] {
        let [x, y, w, h] = self.laid(&self.view).1.rect(id).unwrap().to_px();
        [x + w / 2, y + h / 2]
    }

    /// The list `view` draws as it is, live.
    fn live(&self, view: &UiView) -> DrawList {
        let (tree, out) = self.laid(view);
        let strings = Strings::new(Some(&self.catalog), &self.env.locale);
        let mut list = DrawList::default();
        draw(
            &tree,
            &out,
            &Theme::default(),
            &self.env,
            &strings,
            view,
            &mut list,
        );
        list
    }

    /// The settled view of `view`, and the list a capture draws with it.
    fn settled(&self, view: &UiView) -> (UiView, DrawList) {
        let (tree, out) = self.laid(view);
        let settled = view.settled(&tree, &out);
        (settled.clone(), self.live(&settled))
    }

    /// Captures of `view`, settled, at both sizes.
    fn captures(&self, capturer: &mut Capturer, view: &UiView) -> Vec<Vec<u8>> {
        let list = self.settled(view).1;
        let camera = G::view(self.session.state());
        SIZES
            .map(|size| capturer.capture(&list, &camera, size).unwrap().pixels)
            .to_vec()
    }

    /// Asserts the view shows something a fresh view does not, and captures exactly as a fresh view does.
    fn settles(&self, capturer: &mut Capturer, what: &str) {
        let fresh = UiView::new();
        assert_ne!(
            format!("{:?}", self.live(&self.view)),
            format!("{:?}", self.live(&fresh)),
            "{what} shows live"
        );
        let want = self.captures(capturer, &fresh);
        assert!(
            self.captures(capturer, &self.view) == want,
            "{what} captures as a fresh view"
        );
    }
}

#[test]
fn hover_press_tweens_drags_tooltips_and_edits_settle() {
    let mut capturer = Capturer::new().expect("the software adapter");
    let mut host = Host::new(new_session());
    let settings = host.centre(SETTINGS);
    host.mouse(host.centre(RENAME), 0, 0);
    assert!(host.view.hover().is_some());
    host.settles(&mut capturer, "a hover");
    host.mouse(settings, LEFT, 0);
    assert_eq!(host.view.pressed(), Some(SETTINGS));
    host.settles(&mut capturer, "a press");
    host.mouse([4, 4], 0, 0);

    let tree = UiTree::of::<Showcase>(host.session.state());
    host.view.advance(&tree, 16, &host.env);
    host.tick(
        UiPointer::default(),
        &[],
        &[],
        Some(UiAction::Activate(INVENTORY)),
    );
    host.tick(UiPointer::default(), &[], &[], None);
    let tree = UiTree::of::<Showcase>(host.session.state());
    host.view.advance(&tree, 16, &host.env);
    assert!(host.view.appearing(BAG).is_some() && !host.view.disappearing().is_empty());
    host.settles(&mut capturer, "a tween");

    let (sword, far) = (host.centre(bag_slot(0)), host.centre(bag_slot(5)));
    host.mouse(sword, LEFT, 0);
    host.mouse(far, LEFT, 0);
    assert!(host.view.drag().is_some());
    host.settles(&mut capturer, "a drag");
    host.mouse(far, 0, 0);
    let slot = host.centre(bag_slot(3));
    let touch = |phase| UiTouch {
        id: 1,
        phase,
        pos: at(slot),
    };
    host.tick(UiPointer::default(), &[touch(TouchPhase::Start)], &[], None);
    for _ in 0..20 {
        host.tick(UiPointer::default(), &[], &[], None);
    }
    assert!(host.view.tooltip().is_some());
    host.settles(&mut capturer, "a tooltip");
    host.tick(
        UiPointer::default(),
        &[touch(TouchPhase::Cancel)],
        &[],
        None,
    );

    let mut host = Host::new(new_session());
    host.tick(
        UiPointer::default(),
        &[],
        &[],
        Some(UiAction::Activate(RENAME)),
    );
    host.tick(
        UiPointer::default(),
        &[],
        &[],
        Some(UiAction::Activate(NAME_FIELD)),
    );
    let typed = [
        TextEvent::Commit("bel".into()),
        TextEvent::Preedit("x".into()),
    ];
    host.tick(UiPointer::default(), &[], &typed, None);
    assert!(host.view.edit().is_some());
    host.settles(&mut capturer, "an edit");
}

const LIST: WidgetId = WidgetId::of("picks", 0);

fn row(i: u32) -> WidgetId {
    WidgetId::of("picks.row", i)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct PickState {
    ui: UiState,
}

struct Picks;

impl Game for Picks {
    type Config = ();
    type State = PickState;
    const NAME: &'static str = "picks";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<PickState, ConfigError> {
        Ok(PickState {
            ui: UiState::default(),
        })
    }

    fn tick(state: &mut PickState, inputs: &Inputs, ctx: &mut TickCtx) {
        ui_tick::<Picks>(state, inputs, ctx, |s| &mut s.ui);
    }

    fn hash(state: &PickState, h: &mut StateHasher) {
        state.ui.hash_into(h);
    }

    fn draw(_state: &PickState, _out: &mut DrawList) {}

    fn view(_state: &PickState) -> View {
        View {
            center: Default::default(),
            half_height: Fx::from_int(8),
        }
    }

    fn ui(state: &PickState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        let place = Place::screen(Anchor::Center);
        ui.screen(WidgetId::of("picks.root", 0), place, |n| {
            n.list(LIST, |n| {
                for i in 0..10 {
                    n.button(row(i), format!("Row {i}")).width(Size::Fill(1));
                }
            })
            .width(Size::Px(300))
            .height(Size::Px(200))
            .gap(4);
        });
        ui.capture_navigation(true);
    }
}

#[test]
fn captures_scroll_the_focused_row_into_view() {
    let mut capturer = Capturer::new().expect("the software adapter");
    let mut host = Host::new(Session::<Picks>::new((), 1, 16).unwrap());
    let (_, start) = host.laid(&UiView::new());
    let [_, top, _, room] = start.rect(LIST).unwrap().to_px();
    let [_, y, _, h] = start.rect(row(8)).unwrap().to_px();
    assert!(y + h > top + room, "row 8 starts below the list's end");
    host.tick(
        UiPointer::default(),
        &[],
        &[],
        Some(UiAction::Focus(row(8))),
    );

    let (settled, _) = host.settled(&UiView::new());
    assert_eq!(settled.scroll(LIST)[1].0 >> 16, y + h - top - room);
    let (_, shown) = host.laid(&settled);
    let [_, sy, _, sh] = shown.rect(row(8)).unwrap().to_px();
    assert_eq!(
        sy + sh,
        top + room,
        "the focused row's bottom meets the list's"
    );

    let want = host.captures(&mut capturer, &UiView::new());
    let list = host.centre(LIST);
    for wheel in [100, -100] {
        host.mouse(list, 0, wheel);
        let (_, live) = host.laid(&host.view);
        assert_ne!(
            live.rect(row(8)),
            shown.rect(row(8)),
            "scrolled away by {wheel}"
        );
        assert!(
            host.captures(&mut capturer, &host.view) == want,
            "scrolled by {wheel}"
        );
    }
}
