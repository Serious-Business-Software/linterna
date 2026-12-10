//! Conformance test 34 of the UI toolkit contract: one scripted walk through the fixture, given as mouse and keys
//! (the desktop runner), as touches ended in the tick after they start (a phone) or in the same tick (the web
//! player, whose frames can carry a whole tap), and as the agent's input (recorded forms, widgets named by key
//! and `navigate`), records the same UI actions in the same order and ends in the same state. The runners' own
//! event plumbing is lane U-6's; here every host drives `Resolver::resolve` directly, as the runners will.

mod support;

use fixed::{Fx, StateHash, Vec2Fx};
use game::buttons::{ACTION, BACK};
use game::mouse_buttons::LEFT;
use game::session::Session;
use game::text::{FontId, measure};
use game::{Game, Inputs, UiAction, UiDir, UiText, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{
    Layout, Resolver, Strings, TextEvent, Theme, TouchPhase, UiEnv, UiPointer, UiTouch, UiView,
    layout, named,
};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn at([x, y]: [i32; 2]) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

/// What one host does for one step of the walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Desktop,
    Phone,
    Web,
    Agent,
}

/// One step of the walk, as an intent. `Type` appends to the field's value, as typing into it does.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// Press the widget with this key name.
    Press(&'static str),
    /// Open the settings tab with this index.
    Tab(i32),
    Move(UiDir),
    Confirm,
    Back,
    Type(&'static str),
}

const WALK: [Step; 9] = [
    Step::Press("title.settings"),
    Step::Move(UiDir::Down),
    Step::Tab(1),
    Step::Back,
    Step::Press("title.rename"),
    Step::Confirm,
    Step::Type("Wren"),
    Step::Move(UiDir::Down),
    Step::Press("name.ok"),
];

#[derive(Default)]
struct Frame {
    pointer: UiPointer,
    touches: Vec<UiTouch>,
    buttons: u16,
    axis: [i8; 2],
    text: Vec<TextEvent>,
    agent: Option<UiAction>,
}

struct Host {
    session: Session<Showcase>,
    resolver: Resolver,
    view: UiView,
    catalog: Catalog,
    recorded: Vec<UiAction>,
}

impl Host {
    fn new() -> Host {
        Host {
            session: new_session(),
            resolver: Resolver::new(),
            view: UiView::new(),
            catalog: catalog(),
            recorded: Vec::new(),
        }
    }

    fn laid(&self) -> (UiTree, Layout) {
        let state = self.session.state();
        let tree = UiTree::of::<Showcase>(state);
        let env = UiEnv::headless();
        let strings = Strings::new(Some(&self.catalog), &env.locale);
        let camera = Showcase::view(state);
        let theme = Theme::default();
        let (laid, _) = layout(&tree, &theme, &env, &strings, &self.view, Some(&camera));
        (tree, laid)
    }

    fn tick(&mut self, f: Frame) {
        let (tree, laid) = self.laid();
        let mut inputs = Inputs {
            ui: f.agent,
            ..Inputs::default()
        };
        inputs.players[0].buttons = f.buttons;
        inputs.players[0].axis = f.axis;
        let env = UiEnv::headless();
        self.resolver.resolve(
            &tree,
            &laid,
            &env,
            &mut self.view,
            f.pointer,
            &f.touches,
            &f.text,
            &mut inputs,
        );
        self.session.step(&inputs);
        let ui = self.session.record().inputs.last().unwrap().ui;
        self.recorded.extend(ui);
    }

    /// The point a pointer presses for `step`: a widget's centre, or the middle of a settings tab.
    fn point(&self, step: Step) -> [i32; 2] {
        let (_, laid) = self.laid();
        let rect = |id: WidgetId| laid.rect(id).unwrap().to_px();
        match step {
            Step::Press(name) => {
                let [x, y, w, h] = rect(named(name).unwrap());
                [x + w / 2, y + h / 2]
            }
            Step::Tab(k) => {
                let font = FontId::DEFAULT.font().size(24).unwrap();
                let width = |s: &str| (measure(font, s).raw() + 65535) / 65536 + 40;
                let before: i32 = ["Sound", "Video", "Controls"][..k as usize]
                    .iter()
                    .map(|s| width(s) + 4)
                    .sum();
                let [x, y, _, _] = rect(TABS);
                [x + before + 10, y + 20]
            }
            _ => unreachable!(),
        }
    }

    fn step(&mut self, kind: Kind, step: Step) {
        let idle = |host: &mut Host| host.tick(Frame::default());
        match (kind, step) {
            (Kind::Agent, _) => {
                let action = self.agent(step);
                self.tick(Frame {
                    agent: action,
                    ..Frame::default()
                });
            }
            (Kind::Desktop, Step::Press(_) | Step::Tab(_)) => {
                let p = self.point(step);
                for buttons in [LEFT, 0] {
                    self.tick(Frame {
                        pointer: UiPointer {
                            pos: Some(at(p)),
                            buttons,
                            wheel: 0,
                        },
                        ..Frame::default()
                    });
                }
            }
            (_, Step::Press(_) | Step::Tab(_)) => {
                let p = self.point(step);
                let touch = |phase| UiTouch {
                    id: 9,
                    phase,
                    pos: at(p),
                };
                if kind == Kind::Web {
                    self.tick(Frame {
                        touches: vec![touch(TouchPhase::Start), touch(TouchPhase::End)],
                        ..Frame::default()
                    });
                } else {
                    for phase in [TouchPhase::Start, TouchPhase::End] {
                        self.tick(Frame {
                            touches: vec![touch(phase)],
                            ..Frame::default()
                        });
                    }
                }
            }
            (_, Step::Move(dir)) => {
                let axis = match dir {
                    UiDir::Up => [0, 1],
                    UiDir::Down => [0, -1],
                    UiDir::Left => [-1, 0],
                    UiDir::Right => [1, 0],
                };
                self.tick(Frame {
                    axis,
                    ..Frame::default()
                });
            }
            (_, Step::Confirm | Step::Back) => {
                let buttons = if matches!(step, Step::Confirm) {
                    ACTION
                } else {
                    BACK
                };
                self.tick(Frame {
                    buttons,
                    ..Frame::default()
                });
            }
            (_, Step::Type(s)) => {
                self.tick(Frame {
                    text: vec![TextEvent::Commit(s.into()), TextEvent::Submit],
                    ..Frame::default()
                });
            }
        }
        idle(self);
        idle(self);
    }

    /// The agent's action for `step`: recorded forms, widgets named by key, and `navigate`.
    fn agent(&self, step: Step) -> Option<UiAction> {
        let (tree, laid) = self.laid();
        Some(match step {
            Step::Press(name) => UiAction::Activate(named(name)?),
            Step::Tab(k) => UiAction::Set(named("settings.tabs")?, k),
            Step::Move(dir) => return Resolver::navigate(&tree, &laid, dir),
            Step::Confirm => UiAction::Activate(tree.focus()?),
            Step::Back => UiAction::Back,
            Step::Type(s) => {
                let field = tree.focus()?;
                let value = tree.get(field)?.text.clone()? + s;
                UiAction::Text {
                    field,
                    chunk: UiText::new(&value)?,
                    last: true,
                }
            }
        })
    }
}

fn walk(kind: Kind) -> (Vec<UiAction>, StateHash) {
    let mut host = Host::new();
    for step in WALK {
        host.step(kind, step);
    }
    (host.recorded, host.session.hash())
}

#[test]
fn every_host_records_the_same_actions() {
    let desktop = walk(Kind::Desktop);
    let expected = vec![
        UiAction::Activate(SETTINGS),
        UiAction::Focus(VOLUME),
        UiAction::Set(TABS, 1),
        UiAction::Back,
        UiAction::Activate(RENAME),
        UiAction::Activate(NAME_FIELD),
        UiAction::Text {
            field: NAME_FIELD,
            chunk: UiText::new("AdaWren").unwrap(),
            last: true,
        },
        UiAction::Focus(NAME_OK),
        UiAction::Activate(NAME_OK),
    ];
    assert_eq!(desktop.0, expected);
    for kind in [Kind::Phone, Kind::Web, Kind::Agent] {
        assert_eq!(walk(kind), desktop, "{kind:?}");
    }
}

#[test]
fn widgets_are_named_by_key_and_index() {
    assert_eq!(named("title.play"), Some(PLAY));
    assert_eq!(named("title.play#0"), Some(PLAY));
    assert_eq!(named("bag.slot#3"), Some(bag_slot(3)));
    assert_eq!(named("bag.slot#x"), None);
    assert_eq!(named("bag.slot#-1"), None);
}

#[test]
fn navigate_resolves_like_a_key_press() {
    let state = ShowState {
        screen: Screen::Settings,
        ..start()
    };
    let tree = UiTree::of::<Showcase>(&state);
    let env = UiEnv::headless();
    let c = catalog();
    let strings = Strings::new(Some(&c), &env.locale);
    let (laid, _) = layout(
        &tree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        None,
    );
    assert_eq!(
        Resolver::navigate(&tree, &laid, UiDir::Down),
        Some(UiAction::Focus(VOLUME))
    );
    assert_eq!(Resolver::navigate(&tree, &laid, UiDir::Up), None);
}
