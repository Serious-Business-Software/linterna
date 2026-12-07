//! UI conformance test 5: `UiState::apply` (through `ui_tick`) turns each checked action into exactly one event and
//! one simulation event (Fixed rule 5).

use fixed::{Fx, WorldPos};
use game::session::Session;
use game::widget::{Anchor, Place, SliderRange, SlotContent, UiEvent, ui_tick};
use game::{
    Atlas, ConfigError, DrawList, Event, Game, Inputs, SpriteId, StateHasher, TickCtx, UiAction,
    UiState, UiText, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[],
};

fn id(key: &str) -> WidgetId {
    WidgetId::of(key, 0)
}

fn slot(i: u32) -> WidgetId {
    WidgetId::of("bag", i)
}

#[derive(Clone, Serialize)]
struct BagState {
    ui: UiState,
    sound: bool,
    volume: i32,
    /// Item tags per slot; 0 is empty.
    bag: [u32; 4],
    modal: bool,
    #[serde(skip)]
    events: Vec<Option<UiEvent>>,
}

struct Bag;

impl Game for Bag {
    type Config = NoConfig;
    type State = BagState;
    const NAME: &'static str = "bag";
    const TICK_RATE: u32 = 60;
    fn init(_config: &NoConfig, _seed: u32) -> Result<BagState, ConfigError> {
        Ok(BagState {
            ui: UiState::default(),
            sound: false,
            volume: 0,
            bag: [1, 0, 2, 0],
            modal: false,
            events: vec![],
        })
    }
    fn tick(state: &mut BagState, inputs: &Inputs, ctx: &mut TickCtx) {
        let event = ui_tick::<Bag>(state, inputs, ctx, |s| &mut s.ui);
        match &event {
            Some(UiEvent::Changed { id: w, value }) if *w == id("sound") => {
                state.sound = *value != 0
            }
            Some(UiEvent::Changed { id: w, value }) if *w == id("volume") => state.volume = *value,
            Some(UiEvent::Moved { from, to }) => {
                let (a, b) = (index(*from), index(*to));
                state.bag.swap(a, b);
            }
            Some(UiEvent::Activated(w)) if *w == id("open") => state.modal = true,
            Some(UiEvent::Back { .. }) => state.modal = false,
            _ => {}
        }
        state.events.push(event);
    }
    fn hash(state: &BagState, h: &mut StateHasher) {
        state.ui.hash_into(h);
        h.write_u32(u32::from(state.sound));
        h.write_i32(state.volume);
        state.bag.iter().for_each(|&t| h.write_u32(t));
    }
    fn draw(_state: &BagState, _out: &mut DrawList) {}
    fn view(_state: &BagState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(state: &BagState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(id("main"), Place::screen(Anchor::Center), |n| {
            n.button(id("open"), "Open").alternate();
            n.toggle(id("sound"), "Sound", state.sound);
            let range = SliderRange {
                min: Fx::ZERO,
                max: Fx::ONE,
                step: Fx(16384),
            };
            n.slider(id("volume"), "Volume", Fx(state.volume), range);
            n.grid(2, |n| {
                for (i, &tags) in state.bag.iter().enumerate() {
                    let item = (tags != 0).then_some(SlotContent {
                        sprite: SpriteId::new(&ATLAS, 0),
                        frame: 0,
                        count: 1,
                        tags,
                    });
                    n.slot(slot(i as u32), item, 1);
                }
            });
            n.text_field(id("name"), "", 5);
            n.text_field(id("other"), "", 8);
        });
        if state.modal {
            ui.modal(id("dialog"), Place::screen(Anchor::Center), |n| {
                n.button(id("ok"), "Ok");
            });
        }
    }
}

fn index(w: WidgetId) -> usize {
    (0..4).find(|&i| slot(i) == w).unwrap() as usize
}

struct Run {
    s: Session<Bag>,
}

impl Run {
    fn new() -> Run {
        Run {
            s: Session::new(NoConfig {}, 1, 8).unwrap(),
        }
    }
    fn act(&mut self, action: Option<UiAction>) -> Option<UiEvent> {
        self.s.step(&Inputs {
            ui: action,
            ..Inputs::default()
        });
        self.s.state().events.last().unwrap().clone()
    }
    fn sim(&self) -> Vec<Event> {
        self.s.events().to_vec()
    }
    fn ui(&self) -> &UiState {
        &self.s.state().ui
    }
}

fn ev(kind: &'static str, w: WidgetId, value: i32) -> Vec<Event> {
    vec![Event {
        kind,
        id: w.0,
        value,
    }]
}

fn chunk(field: &str, s: &str, last: bool) -> Option<UiAction> {
    Some(UiAction::Text {
        field: id(field),
        chunk: UiText::new(s).unwrap(),
        last,
    })
}

#[test]
fn focus_activate_and_alternate_set_focus_and_emit() {
    let mut r = Run::new();
    assert_eq!(
        r.act(Some(UiAction::Focus(id("sound")))),
        Some(UiEvent::Focused(id("sound")))
    );
    assert_eq!(
        (r.ui().focus(), r.sim()),
        (Some(id("sound")), ev("ui.focus", id("sound"), 0))
    );
    assert_eq!(
        r.act(Some(UiAction::Alternate(id("open")))),
        Some(UiEvent::Alternate(id("open")))
    );
    assert_eq!(
        (r.ui().focus(), r.sim()),
        (Some(id("open")), ev("ui.alternate", id("open"), 0))
    );
    assert_eq!(
        r.act(Some(UiAction::Focus(id("name")))),
        Some(UiEvent::Focused(id("name")))
    );
    assert_eq!(
        r.act(Some(UiAction::Activate(id("open")))),
        Some(UiEvent::Activated(id("open")))
    );
    assert_eq!(
        (r.ui().focus(), r.sim()),
        (Some(id("open")), ev("ui.activate", id("open"), 0))
    );
    let back = r.act(Some(UiAction::Back));
    assert_eq!(
        back,
        Some(UiEvent::Back {
            scope: Some(id("dialog"))
        })
    );
    assert_eq!(r.sim(), ev("ui.back", id("dialog"), 0));
    assert_eq!(
        r.ui().focus(),
        Some(id("ok")),
        "repaired into the modal before the action"
    );
    assert_eq!(
        r.act(Some(UiAction::Back)),
        Some(UiEvent::Back { scope: None })
    );
    assert_eq!(r.sim(), ev("ui.back", WidgetId(0), 0));
    assert_eq!(r.act(None), None);
    assert!(r.sim().is_empty());
}

#[test]
fn toggles_and_sliders_change_values() {
    let mut r = Run::new();
    let changed = |v| {
        Some(UiEvent::Changed {
            id: id("sound"),
            value: v,
        })
    };
    assert_eq!(r.act(Some(UiAction::Activate(id("sound")))), changed(1));
    assert_eq!(r.sim(), ev("ui.change", id("sound"), 1));
    assert_eq!(r.ui().focus(), Some(id("sound")));
    assert_eq!(r.act(Some(UiAction::Activate(id("sound")))), changed(0));
    assert_eq!(r.act(Some(UiAction::Set(id("sound"), 9))), changed(1));
    assert!(r.s.state().sound);
    let set = r.act(Some(UiAction::Set(id("volume"), 40000)));
    assert_eq!(
        set,
        Some(UiEvent::Changed {
            id: id("volume"),
            value: 32768
        })
    );
    assert_eq!(r.sim(), ev("ui.change", id("volume"), 32768));
    assert_eq!(r.ui().focus(), Some(id("sound")), "Set does not move focus");
}

#[test]
fn slots_pick_move_and_put_down() {
    let mut r = Run::new();
    assert_eq!(
        r.act(Some(UiAction::Activate(slot(1)))),
        None,
        "an empty slot with nothing held"
    );
    assert!(r.sim().is_empty());
    assert_eq!(r.ui().focus(), Some(slot(1)));
    assert_eq!(
        r.act(Some(UiAction::Activate(slot(0)))),
        Some(UiEvent::Picked(slot(0)))
    );
    assert_eq!(
        (r.ui().held(), r.sim()),
        (Some(slot(0)), ev("ui.pick", slot(0), 0))
    );
    assert_eq!(
        r.act(Some(UiAction::Activate(slot(0)))),
        None,
        "the held slot itself"
    );
    assert_eq!(r.ui().held(), Some(slot(0)));
    let moved = r.act(Some(UiAction::Activate(slot(1))));
    assert_eq!(
        moved,
        Some(UiEvent::Moved {
            from: slot(0),
            to: slot(1)
        })
    );
    assert_eq!((r.ui().held(), r.sim()), (None, ev("ui.move", slot(1), 0)));
    assert_eq!(r.s.state().bag, [0, 1, 2, 0]);
    assert_eq!(
        r.act(Some(UiAction::Activate(slot(2)))),
        Some(UiEvent::Picked(slot(2)))
    );
    assert_eq!(
        r.act(Some(UiAction::Activate(slot(3)))),
        None,
        "slot 3 does not accept tag 2"
    );
    assert_eq!(r.ui().held(), Some(slot(2)));
    assert_eq!(r.act(Some(UiAction::Back)), Some(UiEvent::PutDown(slot(2))));
    assert_eq!(
        (r.ui().held(), r.sim()),
        (None, ev("ui.put_down", slot(2), 0))
    );
    assert_eq!(
        r.act(Some(UiAction::Activate(slot(1)))),
        Some(UiEvent::Picked(slot(1)))
    );
    let drag = r.act(Some(UiAction::Move {
        from: slot(1),
        to: slot(3),
    }));
    assert_eq!(
        drag,
        Some(UiEvent::Moved {
            from: slot(1),
            to: slot(3)
        })
    );
    assert_eq!(r.ui().held(), None, "a move clears the held slot");
    assert_eq!(r.s.state().bag, [0, 0, 2, 1]);
}

#[test]
fn text_arrives_in_chunks_and_commits_truncated() {
    let mut r = Run::new();
    assert_eq!(
        r.act(Some(UiAction::Activate(id("other")))),
        Some(UiEvent::EditStarted(id("other")))
    );
    assert_eq!(r.sim(), ev("ui.edit", id("other"), 0));
    assert_eq!(r.act(chunk("other", "Ada ", false)), None);
    assert!(r.sim().is_empty());
    let done = r.act(chunk("other", "Love", true));
    assert_eq!(
        done,
        Some(UiEvent::TextCommitted {
            id: id("other"),
            text: "Ada Love".into()
        })
    );
    assert_eq!(r.sim(), ev("ui.text", id("other"), 0));
    assert_eq!(r.act(chunk("other", "lost", false)), None);
    r.act(Some(UiAction::Focus(id("sound"))));
    let after = r.act(chunk("other", "kept", true));
    assert_eq!(
        after,
        Some(UiEvent::TextCommitted {
            id: id("other"),
            text: "kept".into()
        }),
        "another action discards"
    );
    assert_eq!(r.act(chunk("other", "gone", false)), None);
    let other = r.act(chunk("name", "abc", true));
    assert_eq!(
        other,
        Some(UiEvent::TextCommitted {
            id: id("name"),
            text: "abc".into()
        }),
        "another field discards"
    );
    r.act(chunk("name", "abc", false));
    let cut = r.act(chunk("name", "d\u{e9}f", true));
    assert_eq!(
        cut,
        Some(UiEvent::TextCommitted {
            id: id("name"),
            text: "abcd".into()
        }),
        "cut at a character boundary"
    );
}

#[test]
fn pending_text_and_held_slots_are_part_of_the_hash() {
    let mut a = Run::new();
    let mut b = Run::new();
    a.act(chunk("other", "x", false));
    b.act(chunk("other", "y", false));
    assert_ne!(a.s.hash(), b.s.hash());
    let mut c = Run::new();
    c.act(chunk("other", "x", false));
    assert_eq!(a.s.hash(), c.s.hash());
    let mut held = Run::new();
    held.act(Some(UiAction::Activate(slot(0))));
    let mut focused = Run::new();
    focused.act(Some(UiAction::Focus(slot(0))));
    assert_ne!(held.s.hash(), focused.s.hash());
}
