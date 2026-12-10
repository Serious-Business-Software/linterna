//! The UI conformance fixture: one game with a title menu, a tactics action menu beside a unit with a unit panel and
//! a turn order bar, a settings screen (tabs, toggles, a slider and a scrolling list of controls), a 6 by 4 inventory
//! with two equipment slots and drag and drop, a modal confirm dialog and a name field. It reads UI only through
//! `Inputs::ui`, so tests drive it with recorded actions alone.

#![allow(dead_code)]

use fixed::{Fx, Vec2Fx, WorldPos};
use game::session::Session;
use game::widget::{
    Anchor, Arg, Justify, Place, PromptControl, Size, SliderRange, SlotContent, Span, TextRef,
    UiEvent, t, t_args, ui_tick,
};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, ConfigError, DrawItem, DrawList, Game, Inputs, SpriteId,
    StateHasher, TickCtx, UiAction, UiState, UiText, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

static RECTS: [AtlasRect; 6] = [
    AtlasRect::new(0, 0, 0, 16, 16),
    AtlasRect::new(0, 16, 0, 16, 16),
    AtlasRect::new(0, 32, 0, 16, 16),
    AtlasRect::new(0, 48, 0, 16, 16),
    AtlasRect::new(0, 64, 0, 16, 16),
    AtlasRect::new(0, 80, 0, 24, 24),
];
static SPRITES: [AtlasSprite; 6] = [
    AtlasSprite::new("potion", 0, 1),
    AtlasSprite::new("sword", 1, 1),
    AtlasSprite::new("shield", 2, 1),
    AtlasSprite::new("gem", 3, 1),
    AtlasSprite::new("coin", 4, 1),
    AtlasSprite::new("panel", 5, 1),
];
static PAGES: [&[u8]; 1] = [include_bytes!("../data/fixture-atlas.png")];

/// The fixture's art: four items, a coin and a 24 by 24 panel for nine-slices.
pub static ATLAS: Atlas = Atlas {
    pages: &PAGES,
    rects: &RECTS,
    sprites: &SPRITES,
};

pub fn sprite(name: &str) -> SpriteId {
    ATLAS.sprite(name).expect("a fixture sprite")
}

/// Item tags: what equipment slots accept.
pub const WEAPON: u32 = 1;
pub const ARMOR: u32 = 2;
pub const CONSUMABLE: u32 = 4;
pub const TREASURE: u32 = 8;
pub const ANY: u32 = WEAPON | ARMOR | CONSUMABLE | TREASURE;

pub const TITLE: WidgetId = WidgetId::of("title", 0);
pub const PLAY: WidgetId = WidgetId::of("title.play", 0);
pub const SETTINGS: WidgetId = WidgetId::of("title.settings", 0);
pub const INVENTORY: WidgetId = WidgetId::of("title.inventory", 0);
pub const RENAME: WidgetId = WidgetId::of("title.rename", 0);
pub const QUIT: WidgetId = WidgetId::of("title.quit", 0);

pub const ACTIONS: WidgetId = WidgetId::of("action", 0);
pub const ATTACK: WidgetId = WidgetId::of("action.attack", 0);
pub const SKILL: WidgetId = WidgetId::of("action.skill", 0);
pub const ITEM: WidgetId = WidgetId::of("action.item", 0);
pub const WAIT: WidgetId = WidgetId::of("action.wait", 0);
pub const UNIT: WidgetId = WidgetId::of("unit", 0);
pub const TURNS: WidgetId = WidgetId::of("turns", 0);

pub const SETTINGS_SCREEN: WidgetId = WidgetId::of("settings", 0);
pub const TABS: WidgetId = WidgetId::of("settings.tabs", 0);
pub const MUTE: WidgetId = WidgetId::of("settings.mute", 0);
pub const VOLUME: WidgetId = WidgetId::of("settings.volume", 0);
pub const FULLSCREEN: WidgetId = WidgetId::of("settings.fullscreen", 0);
pub const CONTROLS: WidgetId = WidgetId::of("settings.controls", 0);
pub const SETTINGS_BACK: WidgetId = WidgetId::of("settings.back", 0);

pub const BAG: WidgetId = WidgetId::of("bag", 0);
pub const HAND: WidgetId = WidgetId::of("equip.hand", 0);
pub const BODY: WidgetId = WidgetId::of("equip.body", 0);

pub const NAME_SCREEN: WidgetId = WidgetId::of("name", 0);
pub const NAME_FIELD: WidgetId = WidgetId::of("name.field", 0);
pub const NAME_OK: WidgetId = WidgetId::of("name.ok", 0);
pub const NAME_BACK: WidgetId = WidgetId::of("name.back", 0);

pub const CONFIRM: WidgetId = WidgetId::of("confirm", 0);
pub const YES: WidgetId = WidgetId::of("confirm.yes", 0);
pub const NO: WidgetId = WidgetId::of("confirm.no", 0);

/// Bag slot `i` (0 to 23, six to a row).
pub fn bag_slot(i: u32) -> WidgetId {
    WidgetId::of("bag.slot", i)
}

/// A row of the controls list.
pub fn control_row(i: u32) -> WidgetId {
    WidgetId::of("settings.control", i)
}

pub const BAG_SLOTS: usize = 24;
/// Slot indices: the bag, then the hand and the body.
pub const SLOTS: usize = BAG_SLOTS + 2;
pub const VOLUME_STEP: Fx = Fx(8192);
pub const NAME_BYTES: u8 = 16;
pub const CONTROL_ROWS: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Screen {
    Title,
    Tactics,
    Settings,
    Inventory,
    Name,
}

/// What the confirm dialog asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ask {
    Quit,
    Discard(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// 0 potion, 1 sword, 2 shield, 3 gem.
    pub kind: u8,
    pub count: u16,
}

impl Item {
    pub fn tags(self) -> u32 {
        [CONSUMABLE, WEAPON, ARMOR, TREASURE][usize::from(self.kind % 4)]
    }
    pub fn key(self) -> &'static str {
        ["item.potion", "item.sword", "item.shield", "item.gem"][usize::from(self.kind % 4)]
    }
    pub fn content(self) -> SlotContent {
        let name = ["potion", "sword", "shield", "gem"][usize::from(self.kind % 4)];
        SlotContent {
            sprite: sprite(name),
            frame: 0,
            count: self.count,
            tags: self.tags(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShowConfig {
    #[serde(default)]
    pub gold: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShowState {
    pub ui: UiState,
    pub screen: Screen,
    pub confirm: Option<Ask>,
    pub quit: bool,
    pub muted: bool,
    pub fullscreen: bool,
    /// Raw `Fx` in 0..=1, in steps of [`VOLUME_STEP`].
    pub volume: i32,
    pub tab: u16,
    pub slots: [Option<Item>; SLOTS],
    pub gold: u32,
    pub name: String,
    #[serde(with = "game::serde_pos")]
    pub unit: WorldPos,
    /// Raw `Fx` in 0..=1.
    pub hp: i32,
    pub turn: u32,
    pub attacks: u32,
}

pub struct Showcase;

fn slot_ids() -> [WidgetId; SLOTS] {
    std::array::from_fn(|i| match i {
        BAG_SLOTS => HAND,
        25 => BODY,
        _ => bag_slot(i as u32),
    })
}

fn slot_index(id: WidgetId) -> Option<usize> {
    slot_ids().iter().position(|&s| s == id)
}

impl Showcase {
    fn on_event(state: &mut ShowState, event: UiEvent) {
        if let Some(ask) = state.confirm {
            match event {
                UiEvent::Activated(YES) => {
                    state.confirm = None;
                    match ask {
                        Ask::Quit => state.quit = true,
                        Ask::Discard(i) => state.slots[usize::from(i)] = None,
                    }
                }
                UiEvent::Activated(NO) | UiEvent::Back { .. } => state.confirm = None,
                _ => {}
            }
            return;
        }
        match (state.screen, event) {
            (Screen::Title, UiEvent::Activated(id)) => match id {
                PLAY => state.screen = Screen::Tactics,
                SETTINGS => state.screen = Screen::Settings,
                INVENTORY => state.screen = Screen::Inventory,
                RENAME => state.screen = Screen::Name,
                QUIT => state.confirm = Some(Ask::Quit),
                _ => {}
            },
            (Screen::Tactics, UiEvent::Activated(ATTACK)) => {
                state.attacks += 1;
                state.hp = (state.hp - 8192).max(0);
            }
            (Screen::Tactics, UiEvent::Activated(ITEM)) => state.screen = Screen::Inventory,
            (Screen::Tactics, UiEvent::Activated(WAIT)) => state.turn += 1,
            (Screen::Settings, UiEvent::Changed { id, value }) => match id {
                MUTE => state.muted = value != 0,
                FULLSCREEN => state.fullscreen = value != 0,
                VOLUME => state.volume = value,
                TABS => state.tab = value as u16,
                _ => {}
            },
            (Screen::Settings, UiEvent::Activated(SETTINGS_BACK)) => state.screen = Screen::Title,
            (Screen::Inventory, UiEvent::Moved { from, to }) => {
                if let (Some(a), Some(b)) = (slot_index(from), slot_index(to)) {
                    state.slots.swap(a, b);
                }
            }
            (Screen::Inventory, UiEvent::Alternate(id)) => {
                if let Some(i) = slot_index(id) {
                    state.confirm = Some(Ask::Discard(i as u8));
                }
            }
            (
                Screen::Name,
                UiEvent::TextCommitted {
                    id: NAME_FIELD,
                    text,
                },
            ) => state.name = text,
            (Screen::Name, UiEvent::Activated(NAME_OK | NAME_BACK)) => state.screen = Screen::Title,
            (screen, UiEvent::Back { scope: None }) if screen != Screen::Title => {
                state.screen = Screen::Title;
            }
            _ => {}
        }
    }

    fn title(state: &ShowState, ui: &mut UiTree) {
        ui.screen(TITLE, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.label(t("title.name")).class("heading");
                let who = Arg::Text(state.name.clone());
                n.label(t_args("title.welcome", vec![("name", who)]));
                n.button(PLAY, t("title.play"));
                n.button(SETTINGS, t("title.settings"));
                n.button(INVENTORY, t("title.inventory"));
                n.button(RENAME, t("title.rename"));
                n.button(QUIT, t("title.quit")).class("danger");
            })
            .class("menu")
            .gap(8)
            .padding([16, 24, 16, 24])
            .align(Anchor::Center);
        });
    }

    fn tactics(state: &ShowState, ui: &mut UiTree) {
        ui.screen(TURNS, Place::safe(Anchor::Top).offset(0, 8), |n| {
            n.row(|n| {
                for name in ["sword", "shield", "gem", "potion"] {
                    n.image(sprite(name), 0)
                        .width(Size::Px(32))
                        .height(Size::Px(32));
                }
            })
            .gap(4)
            .padding([4, 4, 4, 4])
            .class("panel");
        });
        let at = Place::world(state.unit, Anchor::Left).offset(24, 0);
        ui.screen(ACTIONS, at, |n| {
            n.column(|n| {
                n.button(ATTACK, t("action.attack")).width(Size::Fill(1));
                n.button(SKILL, t("action.skill"))
                    .enabled(false)
                    .width(Size::Fill(1));
                n.button(ITEM, t("action.item")).width(Size::Fill(1));
                n.button(WAIT, t("action.wait")).width(Size::Fill(1));
            })
            .class("menu")
            .gap(4)
            .padding([8, 8, 8, 8])
            .wrap();
        });
        ui.screen(UNIT, Place::safe(Anchor::BottomLeft).offset(16, -16), |n| {
            n.column(|n| {
                n.label(t("unit.name")).class("heading");
                n.row(|n| {
                    n.label(t("unit.hp"));
                    n.progress(Fx(state.hp))
                        .width(Size::Px(120))
                        .height(Size::Px(12));
                })
                .gap(8)
                .align(Anchor::Left);
                let turn = Arg::Int(i64::from(state.turn));
                n.label(t_args("unit.turn", vec![("turn", turn)]))
                    .class("small");
            })
            .class("panel")
            .gap(4)
            .padding([8, 12, 8, 12]);
        });
    }

    fn settings(state: &ShowState, ui: &mut UiTree) {
        ui.screen(SETTINGS_SCREEN, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.label(t("settings.title")).class("heading");
                let tabs = [t("tab.sound"), t("tab.video"), t("tab.controls")];
                n.tabs(TABS, &tabs, state.tab).width(Size::Fill(1));
                match state.tab {
                    0 => {
                        n.toggle(MUTE, t("settings.mute"), state.muted);
                        let range = SliderRange {
                            min: Fx::ZERO,
                            max: Fx::ONE,
                            step: VOLUME_STEP,
                        };
                        n.slider(VOLUME, t("settings.volume"), Fx(state.volume), range)
                            .width(Size::Fill(1));
                    }
                    1 => {
                        n.toggle(FULLSCREEN, t("settings.fullscreen"), state.fullscreen);
                        n.label(t("settings.video_note"))
                            .max_lines(2)
                            .class("small");
                    }
                    _ => {
                        n.rich(vec![
                            Span::Text {
                                text: t("controls.press"),
                                color: None,
                            },
                            Span::Prompt(PromptControl::Confirm),
                            Span::Text {
                                text: t("controls.to_choose"),
                                color: Some("accent"),
                            },
                            Span::Prompt(PromptControl::Back),
                            Span::Text {
                                text: t("controls.to_go_back"),
                                color: None,
                            },
                        ]);
                        n.list(CONTROLS, |n| {
                            for i in 0..CONTROL_ROWS {
                                n.row(|n| {
                                    n.label(t(CONTROL_KEYS[i as usize])).width(Size::Fill(1));
                                    n.rich(vec![Span::Prompt(PromptControl::Button(1 << i))]);
                                })
                                .gap(8)
                                .width(Size::Fill(1));
                            }
                        })
                        .height(Size::Px(120))
                        .width(Size::Fill(1))
                        .padding([0, 6, 0, 0]);
                    }
                }
                n.row(|n| {
                    n.spacer().width(Size::Fill(1));
                    n.button(SETTINGS_BACK, t("settings.back"));
                })
                .width(Size::Fill(1));
            })
            .class("panel")
            .width(Size::Px(480))
            .gap(12)
            .padding([16, 16, 16, 16]);
        });
    }

    fn inventory(state: &ShowState, ui: &mut UiTree) {
        ui.screen(BAG, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.row(|n| {
                    n.label(t("bag.title")).class("heading");
                    n.spacer().width(Size::Fill(1));
                    n.image(sprite("coin"), 0);
                    let gold = Arg::Int(i64::from(state.gold));
                    n.label(t_args("bag.gold", vec![("count", gold)]));
                })
                .gap(8)
                .align(Anchor::Left)
                .width(Size::Fill(1));
                n.grid(6, |n| {
                    for i in 0..BAG_SLOTS {
                        let item = state.slots[i];
                        let tip = item.map_or(t("bag.empty"), |it| t(it.key()));
                        n.slot(bag_slot(i as u32), item.map(Item::content), ANY)
                            .tooltip(tip)
                            .alternate()
                            .width(Size::Px(56))
                            .height(Size::Px(56));
                    }
                })
                .gap(4)
                .wrap();
                n.row(|n| {
                    n.label(t("equip.hand"));
                    let hand = state.slots[BAG_SLOTS].map(Item::content);
                    n.slot(HAND, hand, WEAPON)
                        .width(Size::Px(56))
                        .height(Size::Px(56));
                    n.label(t("equip.body"));
                    let body = state.slots[BAG_SLOTS + 1].map(Item::content);
                    n.slot(BODY, body, ARMOR)
                        .width(Size::Px(56))
                        .height(Size::Px(56));
                })
                .gap(8)
                .align(Anchor::Left);
            })
            .class("panel")
            .gap(12)
            .padding([16, 16, 16, 16]);
        });
    }

    fn name(state: &ShowState, ui: &mut UiTree) {
        ui.screen(NAME_SCREEN, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.label(t("name.prompt"));
                n.text_field(NAME_FIELD, &state.name, NAME_BYTES)
                    .width(Size::Px(320));
                n.row(|n| {
                    n.button(NAME_OK, t("name.ok"));
                    n.button(NAME_BACK, t("name.back"));
                })
                .gap(8)
                .justify(Justify::End)
                .width(Size::Fill(1));
            })
            .class("panel")
            .gap(12)
            .padding([16, 16, 16, 16]);
        });
    }

    fn confirm(state: &ShowState, ask: Ask, ui: &mut UiTree) {
        ui.modal(CONFIRM, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                let question = match ask {
                    Ask::Quit => t("confirm.quit"),
                    Ask::Discard(i) => {
                        let item = state.slots[usize::from(i)].map_or("item.none", Item::key);
                        t_args("confirm.discard", vec![("item", Arg::Key(item))])
                    }
                };
                n.label(question).max_lines(3).width(Size::Px(360));
                n.row(|n| {
                    n.button(YES, t("confirm.yes")).class("danger");
                    n.button(NO, t("confirm.no")).order(0);
                })
                .gap(16)
                .justify(Justify::Center)
                .width(Size::Fill(1));
            })
            .class("dialog")
            .gap(16)
            .padding([24, 24, 24, 24]);
        });
    }
}

const CONTROL_KEYS: [&str; 8] = [
    "control.action",
    "control.start",
    "control.back",
    "control.secondary",
    "control.run",
    "control.interact",
    "control.sleep",
    "control.pause",
];

impl Game for Showcase {
    type Config = ShowConfig;
    type State = ShowState;
    const NAME: &'static str = "showcase";
    const TICK_RATE: u32 = 60;

    fn init(config: &ShowConfig, _seed: u32) -> Result<ShowState, ConfigError> {
        let mut slots = [None; SLOTS];
        slots[0] = Some(Item { kind: 1, count: 1 });
        slots[1] = Some(Item { kind: 2, count: 1 });
        slots[2] = Some(Item { kind: 0, count: 3 });
        slots[5] = Some(Item { kind: 3, count: 2 });
        slots[7] = Some(Item { kind: 0, count: 1 });
        Ok(ShowState {
            ui: UiState::default(),
            screen: Screen::Title,
            confirm: None,
            quit: false,
            muted: false,
            fullscreen: false,
            volume: 49152,
            tab: 0,
            slots,
            gold: config.gold,
            name: "Ada".into(),
            unit: WorldPos::from_units(Fx::from_int(4), Fx::from_int(2)),
            hp: Fx::ONE.raw(),
            turn: 1,
            attacks: 0,
        })
    }

    fn tick(state: &mut ShowState, inputs: &Inputs, ctx: &mut TickCtx) {
        if let Some(event) = ui_tick::<Showcase>(state, inputs, ctx, |s| &mut s.ui) {
            Showcase::on_event(state, event);
        }
    }

    fn hash(state: &ShowState, h: &mut StateHasher) {
        state.ui.hash_into(h);
        let screen = state.screen as u32;
        let ask = match state.confirm {
            None => 0,
            Some(Ask::Quit) => 1,
            Some(Ask::Discard(i)) => 2 + u32::from(i),
        };
        for v in [screen, ask, u32::from(state.quit), u32::from(state.muted)] {
            h.write_u32(v);
        }
        h.write_u32(u32::from(state.fullscreen));
        h.write_i32(state.volume);
        h.write_u32(u32::from(state.tab));
        for slot in &state.slots {
            h.write_u32(slot.map_or(0, |i| 1 + u32::from(i.kind) * 65536 + u32::from(i.count)));
        }
        h.write_u32(state.gold);
        h.write_u32(state.name.len() as u32);
        state.name.bytes().for_each(|b| h.write_u32(u32::from(b)));
        h.write_pos(state.unit);
        h.write_i32(state.hp);
        h.write_u32(state.turn);
        h.write_u32(state.attacks);
    }

    fn draw(state: &ShowState, out: &mut DrawList) {
        if state.screen == Screen::Tactics {
            out.push(
                1,
                false,
                DrawItem::Rect {
                    center: state.unit,
                    half: Vec2Fx::new(Fx(32_768), Fx(32_768)),
                    color: Color::Red,
                },
            );
        }
    }

    fn view(_state: &ShowState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(8),
        }
    }

    fn ui(state: &ShowState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        match state.screen {
            Screen::Title => Showcase::title(state, ui),
            Screen::Tactics => Showcase::tactics(state, ui),
            Screen::Settings => Showcase::settings(state, ui),
            Screen::Inventory => Showcase::inventory(state, ui),
            Screen::Name => Showcase::name(state, ui),
        }
        if let Some(ask) = state.confirm {
            Showcase::confirm(state, ask, ui);
        }
        ui.capture_navigation(true);
    }
}

pub fn new_session() -> Session<Showcase> {
    Session::new(ShowConfig { gold: 120 }, 7, 16).expect("the fixture starts")
}

/// The fixture's state at the start, as `new_session` builds it.
pub fn start() -> ShowState {
    Showcase::init(&ShowConfig { gold: 120 }, 7).expect("the fixture starts")
}

/// Inputs carrying one UI action.
pub fn act(action: UiAction) -> Inputs {
    Inputs {
        ui: Some(action),
        ..Inputs::default()
    }
}

/// The actions that commit `text` to `field`, one chunk per tick.
pub fn type_text(field: WidgetId, text: &str) -> Vec<Inputs> {
    let chunks: Vec<UiText> = UiText::chunks(text).collect();
    let last = chunks.len() - 1;
    chunks
        .into_iter()
        .enumerate()
        .map(|(i, chunk)| {
            act(UiAction::Text {
                field,
                chunk,
                last: i == last,
            })
        })
        .collect()
}

/// Every fixture screen as a named state: each settings tab, the inventory with a slot held, the name screen and both
/// confirm dialogs.
pub fn every_screen() -> Vec<(&'static str, ShowState)> {
    let at = |screen: Screen| ShowState { screen, ..start() };
    let mut held = at(Screen::Inventory);
    held.ui = serde_json::from_value(serde_json::json!({
        "focus": bag_slot(2),
        "held": bag_slot(2),
        "text": null,
    }))
    .expect("a UI state");
    let tab = |tab: u16| ShowState {
        tab,
        ..at(Screen::Settings)
    };
    vec![
        ("title", at(Screen::Title)),
        ("tactics", at(Screen::Tactics)),
        ("settings_sound", tab(0)),
        ("settings_video", tab(1)),
        ("settings_controls", tab(2)),
        ("inventory", at(Screen::Inventory)),
        ("inventory_held", held),
        ("name", at(Screen::Name)),
        (
            "confirm_quit",
            ShowState {
                confirm: Some(Ask::Quit),
                ..at(Screen::Title)
            },
        ),
        (
            "confirm_discard",
            ShowState {
                confirm: Some(Ask::Discard(2)),
                ..at(Screen::Inventory)
            },
        ),
    ]
}

/// The fixture's English strings, for a `locale::Catalog`.
pub const STRINGS_EN: &str = r#"{
  "title.name": "Lantern Tactics",
  "title.welcome": "Welcome back, {name}",
  "title.play": "Play",
  "title.settings": "Settings",
  "title.inventory": "Inventory",
  "title.rename": "Change name",
  "title.quit": "Quit",
  "action.attack": "Attack",
  "action.skill": "Skill",
  "action.item": "Item",
  "action.wait": "Wait",
  "unit.name": "Ser Ada",
  "unit.hp": "HP",
  "unit.turn": "Turn {turn}",
  "settings.title": "Settings",
  "tab.sound": "Sound",
  "tab.video": "Video",
  "tab.controls": "Controls",
  "settings.mute": "Mute",
  "settings.volume": "Volume",
  "settings.fullscreen": "Full screen",
  "settings.video_note": "Full screen takes effect the next time the game starts.",
  "settings.back": "Back",
  "controls.press": "Press ",
  "controls.to_choose": " to choose, ",
  "controls.to_go_back": " to go back",
  "control.action": "Action",
  "control.start": "Start",
  "control.back": "Back",
  "control.secondary": "Secondary",
  "control.run": "Run",
  "control.interact": "Interact",
  "control.sleep": "Sleep",
  "control.pause": "Pause",
  "bag.title": "Inventory",
  "bag.gold": {"one": "{count} gold piece", "other": "{count} gold pieces"},
  "bag.empty": "Empty",
  "item.potion": "Potion",
  "item.sword": "Sword",
  "item.shield": "Shield",
  "item.gem": "Gem",
  "item.none": "nothing",
  "equip.hand": "Hand",
  "equip.body": "Body",
  "name.prompt": "What is your name?",
  "name.ok": "OK",
  "name.back": "Back",
  "confirm.quit": "Quit the game? Unsaved progress will be lost.",
  "confirm.discard": "Throw away the {item}?",
  "confirm.yes": "Yes",
  "confirm.no": "No"
}"#;

/// Raw text, for widgets that show names and numbers the game formats itself.
pub fn raw(s: &str) -> TextRef {
    TextRef::Raw(s.to_string())
}
