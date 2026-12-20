use fixed::{Fx, StateHash};
use game::replay::verify;
use game::session::Session;
use game::widget::{Anchor, Place, Size, SliderRange, SlotContent, UiEvent, UiState, UiTree};
use game::{
    Atlas, AtlasSprite, ConfigError, DrawList, Game, Inputs, SpriteId, StateHasher, TickCtx, View,
    WidgetId, WorldPos,
};
use locale::{Catalog, Locale};
use serde::{Deserialize, Serialize};
use ui::a11y::{A11yAction, A11yId, A11yTree, TranslatedAction, translate_action};
use ui::{Resolver, Strings, Theme, UiEnv, UiPointer, UiView, layout};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[AtlasSprite {
        name: "gem",
        first: 0,
        frames: 1,
    }],
};

const SCR: WidgetId = WidgetId::of("scr", 0);
const MODAL: WidgetId = WidgetId::of("modal", 0);
const PLAY: WidgetId = WidgetId::of("play", 0);
const MUTE: WidgetId = WidgetId::of("mute", 0);
const VOL: WidgetId = WidgetId::of("vol", 0);
const TABS: WidgetId = WidgetId::of("tabs", 0);
const SLOT0: WidgetId = WidgetId::of("slot", 0);
const SLOT1: WidgetId = WidgetId::of("slot", 1);
const FIELD: WidgetId = WidgetId::of("field", 0);
const TILE: WidgetId = WidgetId::of("tile", 0);

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
struct Config;

#[derive(Clone, Debug, PartialEq, Serialize)]
struct State {
    ui: UiState,
    started: bool,
    modal: bool,
    muted: bool,
    vol: i32,
    tab: i32,
    slots: [u16; 2],
    name: String,
    tile_hits: u32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            ui: UiState::default(),
            started: false,
            modal: false,
            muted: false,
            vol: 0,
            tab: 0,
            slots: [1, 0],
            name: String::new(),
            tile_hits: 0,
        }
    }
}

struct ReplayGame;

impl Game for ReplayGame {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "sr_replay";
    const TICK_RATE: u32 = 30;
    fn init(_: &Config, _: u32) -> Result<State, ConfigError> {
        Ok(State::default())
    }
    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        let tree = UiTree::of::<ReplayGame>(state);
        if let Some(ev) = state.ui.apply(&tree, inputs.ui, ctx) {
            match ev {
                UiEvent::Activated(id) if id == PLAY => {
                    state.started = true;
                    state.modal = true;
                }
                UiEvent::Changed { id, value } if id == MUTE => state.muted = value != 0,
                UiEvent::Changed { id, value } if id == VOL => state.vol = value,
                UiEvent::Changed { id, value } if id == TABS => state.tab = value,
                UiEvent::Moved { from, to } if from == SLOT0 && to == SLOT1 => {
                    state.slots = [0, 1];
                }
                UiEvent::TextCommitted { id, text } if id == FIELD => state.name = text,
                UiEvent::Activated(id) if id == TILE => state.tile_hits += 1,
                UiEvent::Back { .. } => state.modal = false,
                _ => {}
            }
        }
    }
    fn hash(state: &State, h: &mut StateHasher) {
        h.write_u32(u32::from(state.started));
        h.write_u32(u32::from(state.modal));
        h.write_u32(u32::from(state.muted));
        h.write_i32(state.vol);
        h.write_i32(state.tab);
        h.write_u32(u32::from(state.slots[0]));
        h.write_u32(u32::from(state.slots[1]));
        h.write_u32(state.name.len() as u32);
        for b in state.name.bytes() {
            h.write_u32(u32::from(b));
        }
        h.write_u32(state.tile_hits);
    }
    fn draw(_: &State, _: &mut DrawList) {}
    fn view(_: &State) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(4),
        }
    }
    fn ui(state: &State, ui: &mut UiTree) {
        ui.begin(&state.ui);
        let sprite = SpriteId::new(&ATLAS, 0);
        let slot_of = |count: u16| {
            (count > 0).then_some(SlotContent {
                sprite,
                frame: 0,
                count,
                tags: 1,
            })
        };
        ui.screen(SCR, Place::screen(Anchor::TopLeft), |c| {
            c.button(PLAY, "Play");
            c.toggle(MUTE, "Mute", state.muted);
            c.slider(
                VOL,
                "Volume",
                Fx(state.vol),
                SliderRange {
                    min: Fx::ZERO,
                    max: Fx::from_int(10),
                    step: Fx::ONE,
                },
            );
            c.tabs(TABS, &["Audio".into(), "Video".into()], state.tab as u16);
            c.slot(SLOT0, slot_of(state.slots[0]), 1);
            c.slot(SLOT1, slot_of(state.slots[1]), 1);
            c.text_field(FIELD, &state.name, 32);
            c.element(TILE, "Tile")
                .place(Place::world(
                    WorldPos::from_units(Fx::ZERO, Fx::ZERO),
                    Anchor::Center,
                ))
                .width(Size::Px(32))
                .height(Size::Px(32));
        });
        if state.modal {
            ui.modal(MODAL, Place::screen(Anchor::Center), |m| {
                m.label("Paused");
            });
        }
    }
}

fn run_script(locale_tag: &str) -> (Session<ReplayGame>, Vec<StateHash>) {
    let loc = Locale::parse(locale_tag).unwrap();
    let catalog = Catalog::new(loc.clone());
    let strings = Strings::new(Some(&catalog), &loc);
    let theme = Theme::default();
    let env = UiEnv::headless();
    let mut session = Session::<ReplayGame>::new(Config, 7, 16).unwrap();
    let mut resolver = Resolver::new();
    let mut view = UiView::new();
    let mut tab_focus = None;

    let steps: Vec<(A11yId, A11yAction)> = vec![
        (A11yId::widget(PLAY), A11yAction::Focus),
        (A11yId::widget(PLAY), A11yAction::Activate),
        (A11yId::widget(MODAL), A11yAction::Dismiss),
        (A11yId::widget(MUTE), A11yAction::Activate),
        (A11yId::widget(VOL), A11yAction::Increment),
        (A11yId::tab(TABS, 1), A11yAction::SelectTab(1)),
        (A11yId::widget(SLOT0), A11yAction::Activate),
        (A11yId::widget(SLOT1), A11yAction::Activate),
        (A11yId::widget(FIELD), A11yAction::SetText("Ada".into())),
        (A11yId::widget(TILE), A11yAction::Activate),
    ];

    let mut hashes = Vec::new();
    for (target_id, action) in steps {
        let tree = UiTree::of::<ReplayGame>(session.state());
        let (laid, _) = layout(
            &tree,
            &theme,
            &env,
            &strings,
            &view,
            Some(&ReplayGame::view(session.state())),
        );
        let a11y = A11yTree::build(&tree, &laid, &env, &strings, &view, tab_focus, &[]);
        let node = a11y.node(target_id).unwrap();
        match translate_action(
            &tree,
            node,
            &action,
            &mut view,
            &laid,
            resolver.pending_focus(),
            &mut tab_focus,
        ) {
            TranslatedAction::None => {}
            TranslatedAction::Single(a) => {
                assert_eq!(resolver.queue_a11y_action(a), None);
            }
            TranslatedAction::Text {
                field,
                chunks,
                clear_pending,
            } => {
                assert_eq!(
                    resolver.queue_a11y_text(field, &chunks, clear_pending, &mut view),
                    None
                );
            }
        }
        loop {
            let t = UiTree::of::<ReplayGame>(session.state());
            let (l, _) = layout(
                &t,
                &theme,
                &env,
                &strings,
                &view,
                Some(&ReplayGame::view(session.state())),
            );
            let mut inputs = Inputs::default();
            resolver.resolve(
                &t,
                &l,
                &env,
                &mut view,
                UiPointer::default(),
                &[],
                &[],
                &mut inputs,
            );
            hashes.push(session.step(&inputs));
            if resolver.queued() == 0 {
                break;
            }
        }
    }
    (session, hashes)
}

#[test]
fn screen_reader_actions_record_verify_seek_and_ignore_locale() {
    let (en_sess, en_hashes) = run_script("en");
    let (ar_sess, ar_hashes) = run_script("ar");
    assert_eq!(en_hashes, ar_hashes);
    assert_eq!(en_sess.state(), ar_sess.state());
    let s = en_sess.state();
    assert!(s.started);
    assert!(!s.modal);
    assert!(s.muted);
    assert_eq!(s.vol, Fx::ONE.raw());
    assert_eq!(s.tab, 1);
    assert_eq!(s.slots, [0, 1]);
    assert_eq!(s.name, "Ada");
    assert_eq!(s.tile_hits, 1);

    // Replay verification passes identically.
    let replay = en_sess.record();
    assert!(verify::<ReplayGame>(&replay).unwrap().is_none());

    // Seek mid-replay and step forward -> identical state hashes.
    let mut seeker = Session::<ReplayGame>::new(Config, 7, 16).unwrap();
    for i in &replay.inputs {
        seeker.step(i);
    }
    let mid = (en_hashes.len() / 2) as u32;
    assert_eq!(seeker.seek(mid).unwrap(), en_hashes[mid as usize - 1]);
    for (tick, i) in replay.inputs.iter().enumerate().skip(mid as usize) {
        assert_eq!(seeker.step(i), en_hashes[tick], "tick {tick}");
    }
}
