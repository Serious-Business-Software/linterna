//! Tactics: a small turn-based skirmish that shows the UI toolkit. Pick one of your three units with the row of
//! buttons at the bottom; its panel at the top left shows its health, and an action menu floats beside it on the
//! board (anchored to the world, so it follows the unit). Advance steps toward the nearest enemy, Attack hits one
//! beside you after a confirm dialog, Wait ends the unit's turn, and End turn (also confirmed) lets the enemies
//! answer. Everything that matters (the selection, the dialog, the focus) is simulation state changed only by
//! recorded UI actions, so a replay, the agent and a bug report all see the same menus.

use crate::sprites::{COIN, DIRT, DODGE_CHASER, GRASS, HERO};
use linterna::game::a11y::{A11yRole, Announcement};
use linterna::game::widget::{Axis, Justify, Node, SlotContent};
use linterna::locale::{Catalog, Locale};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

/// The board's size in tiles.
pub const BOARD: [i32; 2] = [10, 6];

pub const UNITS: WidgetId = WidgetId::of("units", 0);
pub const PANEL: WidgetId = WidgetId::of("panel", 0);
pub const ACTIONS: WidgetId = WidgetId::of("actions", 0);
pub const ADVANCE: WidgetId = WidgetId::of("actions.advance", 0);
pub const ATTACK: WidgetId = WidgetId::of("actions.attack", 0);
pub const WAIT: WidgetId = WidgetId::of("actions.wait", 0);
pub const END_TURN: WidgetId = WidgetId::of("units.end", 0);
pub const CONFIRM: WidgetId = WidgetId::of("confirm", 0);
pub const YES: WidgetId = WidgetId::of("confirm.yes", 0);
pub const NO: WidgetId = WidgetId::of("confirm.no", 0);
pub const ITEMS: WidgetId = WidgetId::of("units.items", 0);
pub const BAG: WidgetId = WidgetId::of("bag", 0);
pub const BAG_SCROLL: WidgetId = WidgetId::of("bag.scroll", 0);
pub const HAND: WidgetId = WidgetId::of("bag.hand", 0);
pub const CLOSE: WidgetId = WidgetId::of("bag.close", 0);
pub const BOARD_SCREEN: WidgetId = WidgetId::of("board", 0);
/// Item tags: what a slot accepts. Every item is an `ITEM`; the hand takes only weapons, the bag anything.
pub const ITEM: u32 = 1;
pub const WEAPON: u32 = 2;
pub const ANY: u32 = u32::MAX;

/// Slot `i` of the bag.
pub fn bag_slot(i: usize) -> WidgetId {
    WidgetId::of("bag.slot", i as u32)
}

/// The button that selects ally `n`.
pub fn pick(n: usize) -> WidgetId {
    WidgetId::of("units.pick", n as u32)
}

/// The focusable board element for living unit `i`.
pub fn board_unit(i: usize) -> WidgetId {
    WidgetId::of("board.unit", i as u32)
}

const ANNOUNCEMENTS: &[Announcement] = &[
    Announcement::polite("tactics.unit_selected", "tactics.unit_selected"),
    Announcement::polite("tactics.advance", "tactics.advance"),
    Announcement::polite("tactics.attack", "tactics.attack"),
    Announcement::polite("tactics.damage", "tactics.damage"),
    Announcement::assertive("tactics.ko", "tactics.ko"),
    Announcement::polite("tactics.heal", "tactics.heal"),
    Announcement::polite("tactics.item_moved", "tactics.item_moved"),
    Announcement::polite("tactics.turn_changed", "tactics.turn_changed"),
];

/// Localized English and Arabic announcement string catalog for `Tactics`.
pub fn catalog() -> Catalog {
    let en = Locale::parse("en").expect("static locale");
    let ar = Locale::parse("ar").expect("static locale");
    let mut cat = Catalog::new(en.clone());
    cat.load(
        en,
        "en.json",
        r#"{
            "tactics.unit_selected": "Unit {id} selected, {value} HP",
            "tactics.advance": "Unit {id} advanced",
            "tactics.attack": "Unit {id} attacked for {value} damage",
            "tactics.damage": "Unit {id} took {value} damage",
            "tactics.ko": "Unit {id} defeated",
            "tactics.heal": "Unit {id} healed {value} HP",
            "tactics.item_moved": "Item moved to slot {id}",
            "tactics.turn_changed": "Turn {value}"
        }"#,
    )
    .expect("valid tactics en catalog");
    cat.load(
        ar,
        "ar.json",
        r#"{
            "tactics.unit_selected": "تم اختيار الوحدة {id}، الصحة {value}",
            "tactics.advance": "تقدمت الوحدة {id}",
            "tactics.attack": "هاجمت الوحدة {id} بضرر {value}",
            "tactics.damage": "تلقت الوحدة {id} ضرر {value}",
            "tactics.ko": "تمت هزيمة الوحدة {id}",
            "tactics.heal": "شفيت الوحدة {id} بمقدار {value}",
            "tactics.item_moved": "نقل العنصر إلى الخانة {id}",
            "tactics.turn_changed": "الدور {value}"
        }"#,
    )
    .expect("valid tactics ar catalog");
    cat
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct TacticsConfig {
    /// How many slots the shared bag has, 1 to 600.
    pub bag_slots: u16,
}

impl Default for TacticsConfig {
    fn default() -> Self {
        TacticsConfig { bag_slots: 24 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Unit {
    pub name: &'static str,
    pub tile: [i32; 2],
    pub hp: u8,
    pub max_hp: u8,
    pub ally: bool,
    /// Whether the unit has used its turn.
    pub done: bool,
}

/// What a bag slot can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Item {
    /// Healing herbs; drink one (right click or long press) to heal the selected unit by 3.
    Herb(u16),
    /// A throwing stone: in the hand, attacks hit for 6 instead of 4.
    Stone,
    Coins(u16),
}

impl Item {
    pub fn content(self) -> SlotContent {
        let (sprite, count, tags) = match self {
            Item::Herb(n) => (GRASS, n, ITEM),
            Item::Stone => (DIRT, 1, ITEM | WEAPON),
            Item::Coins(n) => (COIN, n, ITEM),
        };
        SlotContent {
            sprite,
            frame: 0,
            count,
            tags,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Item::Herb(_) => "Herb: right click or hold to heal the selected unit",
            Item::Stone => "Stone: drag it to the hand to hit harder",
            Item::Coins(_) => "Coins",
        }
    }
}

/// What the open confirm dialog asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Ask {
    /// Attack the enemy with this index.
    Attack(usize),
    EndTurn,
}

#[derive(Clone, Debug, Serialize)]
pub struct TacticsState {
    pub ui: UiState,
    pub units: Vec<Unit>,
    /// The selected ally, by index into `units`.
    pub selected: Option<usize>,
    pub confirm: Option<Ask>,
    pub turn: u32,
    /// The bag's slots, then the hand.
    pub slots: Vec<Option<Item>>,
    pub bag_open: bool,
}

fn unit(name: &'static str, tile: [i32; 2], hp: u8, ally: bool) -> Unit {
    Unit {
        name,
        tile,
        hp,
        max_hp: hp,
        ally,
        done: false,
    }
}

fn steps(a: [i32; 2], b: [i32; 2]) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs()
}

/// The centre of a tile in world units; the board is centred on the origin.
pub fn tile_center(tile: [i32; 2]) -> WorldPos {
    let half = Fx::ONE / Fx::from_int(2);
    let [x, y] = [tile[0] - BOARD[0] / 2, tile[1] - BOARD[1] / 2].map(Fx::from_int);
    WorldPos::from_units(x + half, y + half)
}

impl TacticsState {
    /// The living unit of the other side nearest to unit `i`, first by index on a tie.
    fn nearest_foe(&self, i: usize) -> Option<usize> {
        let me = self.units[i];
        let foes = self.units.iter().enumerate();
        let foes = foes.filter(|(_, u)| u.ally != me.ally && u.hp > 0);
        foes.min_by_key(|(_, u)| steps(u.tile, me.tile))
            .map(|(n, _)| n)
    }

    /// The enemy unit `i` can attack now: a living one on a neighbouring tile.
    pub fn target(&self, i: usize) -> Option<usize> {
        let foe = self.nearest_foe(i)?;
        (steps(self.units[foe].tile, self.units[i].tile) == 1).then_some(foe)
    }

    /// Moves unit `i` one tile toward its nearest foe, horizontally first, onto a free tile only.
    fn advance(&mut self, i: usize, ctx: &mut TickCtx) {
        let Some(foe) = self.nearest_foe(i) else {
            return;
        };
        let ([x, y], [fx, fy]) = (self.units[i].tile, self.units[foe].tile);
        let tries = [[x + (fx - x).signum(), y], [x, y + (fy - y).signum()]];
        let free =
            |t: &[i32; 2]| *t != [x, y] && self.units.iter().all(|u| u.hp == 0 || u.tile != *t);
        if let Some(&tile) = tries.iter().find(|t| free(t) && steps(**t, [fx, fy]) > 0) {
            self.units[i].tile = tile;
            ctx.emit_at("tactics.advance", i as u32, 0, tile_center(tile));
        }
    }

    /// The slot an id names: a bag slot, or the hand after the bag.
    fn slot_index(&self, id: WidgetId) -> Option<usize> {
        let hand = self.slots.len() - 1;
        (0..hand)
            .find(|&i| bag_slot(i) == id)
            .or((id == HAND).then_some(hand))
    }

    fn on_bag_event(&mut self, event: UiEvent, ctx: &mut TickCtx) {
        match event {
            UiEvent::Moved { from, to } => {
                if let (Some(a), Some(b)) = (self.slot_index(from), self.slot_index(to)) {
                    self.slots.swap(a, b);
                    ctx.emit("tactics.item_moved", b as u32, 0);
                }
            }
            UiEvent::Alternate(id) => {
                let (Some(i), Some(me)) = (self.slot_index(id), self.selected) else {
                    return;
                };
                if let Some(Item::Herb(n)) = self.slots[i] {
                    let u = &mut self.units[me];
                    let before = u.hp;
                    u.hp = (u.hp + 3).min(u.max_hp);
                    let healed = i32::from(u.hp.saturating_sub(before));
                    self.slots[i] = (n > 1).then_some(Item::Herb(n - 1));
                    ctx.emit("tactics.heal", me as u32, healed);
                }
            }
            UiEvent::Activated(CLOSE) | UiEvent::Back { .. } => self.bag_open = false,
            _ => {}
        }
    }

    fn hit(&mut self, foe: usize, damage: u8, ctx: &mut TickCtx) {
        let pos = tile_center(self.units[foe].tile);
        self.units[foe].hp = self.units[foe].hp.saturating_sub(damage);
        ctx.emit_at("tactics.damage", foe as u32, i32::from(damage), pos);
        if self.units[foe].hp == 0 {
            ctx.emit_at("tactics.ko", foe as u32, 0, pos);
        }
    }

    /// The enemies' answer: each living enemy attacks a neighbour or advances; then a new turn starts.
    fn end_turn(&mut self, ctx: &mut TickCtx) {
        for i in 0..self.units.len() {
            if self.units[i].ally || self.units[i].hp == 0 {
                continue;
            }
            match self.target(i) {
                Some(ally) => self.hit(ally, 2, ctx),
                None => self.advance(i, ctx),
            }
        }
        for u in &mut self.units {
            u.done = false;
        }
        self.selected = self.selected.filter(|&s| self.units[s].hp > 0);
        self.turn += 1;
        ctx.emit("tactics.turn_changed", self.turn, self.turn as i32);
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut TickCtx) {
        if let Some(ask) = self.confirm {
            match event {
                UiEvent::Activated(YES) => {
                    self.confirm = None;
                    match (ask, self.selected) {
                        (Ask::Attack(foe), Some(me)) => {
                            let stone = self.slots.last() == Some(&Some(Item::Stone));
                            let dmg = if stone { 6 } else { 4 };
                            let pos = tile_center(self.units[foe].tile);
                            ctx.emit_at("tactics.attack", foe as u32, i32::from(dmg), pos);
                            self.hit(foe, dmg, ctx);
                            self.units[me].done = true;
                        }
                        (Ask::EndTurn, _) => self.end_turn(ctx),
                        _ => {}
                    }
                }
                UiEvent::Activated(NO) | UiEvent::Back { .. } => self.confirm = None,
                _ => {}
            }
            return;
        }
        if self.bag_open {
            self.on_bag_event(event, ctx);
            return;
        }
        let me = self.selected;
        match (event, me) {
            (UiEvent::Activated(id), _) if (0..3).any(|n| pick(n) == id) => {
                let idx = (0..3).find(|&n| pick(n) == id);
                self.selected = idx;
                if let Some(i) = idx {
                    ctx.emit(
                        "tactics.unit_selected",
                        i as u32,
                        i32::from(self.units[i].hp),
                    );
                }
            }
            (UiEvent::Activated(id), _) if (0..self.units.len()).any(|i| board_unit(i) == id) => {
                if let Some(i) = (0..self.units.len()).find(|&i| board_unit(i) == id) {
                    if self.units[i].hp == 0 {
                        return;
                    }
                    if self.units[i].ally {
                        self.selected = Some(i);
                        ctx.emit(
                            "tactics.unit_selected",
                            i as u32,
                            i32::from(self.units[i].hp),
                        );
                    } else if let Some(sel) = me
                        && self.target(sel) == Some(i)
                    {
                        self.confirm = Some(Ask::Attack(i));
                    }
                }
            }
            (UiEvent::Activated(ADVANCE), Some(me)) => {
                self.advance(me, ctx);
                self.units[me].done = true;
            }
            (UiEvent::Activated(ATTACK), Some(me)) => {
                self.confirm = self.target(me).map(Ask::Attack)
            }
            (UiEvent::Activated(WAIT), Some(me)) => self.units[me].done = true,
            (UiEvent::Activated(END_TURN), _) => self.confirm = Some(Ask::EndTurn),
            (UiEvent::Activated(ITEMS), _) => self.bag_open = true,
            (UiEvent::Back { scope: None }, _) => self.selected = None,
            _ => {}
        }
    }
}

pub struct Tactics;

impl Tactics {
    fn panel(state: &TacticsState, me: usize, n: &mut Node) {
        let u = state.units[me];
        n.column(|n| {
            n.label(u.name).class("heading");
            let hp = Fx::from_int(i32::from(u.hp)) / Fx::from_int(i32::from(u.max_hp));
            n.progress(hp)
                .width(Size::Px(200))
                .a11y_name(format!("{} HP", u.name))
                .a11y_value(format!("{} of {}", u.hp, u.max_hp));
            n.label(format!("HP {} of {}", u.hp, u.max_hp));
            let status = if u.done { "Done this turn" } else { "Ready" };
            n.label(status);
        })
        .class("panel")
        .gap(6)
        .padding([12, 16, 12, 16]);
    }

    fn actions(state: &TacticsState, me: usize, n: &mut Node) {
        let ready = !state.units[me].done;
        n.column(|n| {
            n.button(ADVANCE, "Advance").enabled(ready);
            let can_hit = ready && state.target(me).is_some();
            n.button(ATTACK, "Attack").enabled(can_hit);
            n.button(WAIT, "Wait").enabled(ready);
        })
        .class("panel")
        .gap(4)
        .padding([8, 8, 8, 8]);
    }

    /// The bag as a modal: a scrolling grid of slots, the hand, and Close. Drag an item (or pick it up with Enter
    /// or a pad and put it down elsewhere) to move it.
    fn bag(state: &TacticsState, ui: &mut UiTree) {
        let hand = state.slots.len() - 1;
        ui.modal(BAG, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.label("Bag").class("heading");
                n.scroll(BAG_SCROLL, Axis::Vertical, |n| {
                    n.grid(8, |n| {
                        for (i, item) in state.slots[..hand].iter().enumerate() {
                            let tip = item.map_or("Empty", |it| it.name());
                            n.slot(bag_slot(i), item.map(Item::content), ANY)
                                .tooltip(tip.into())
                                .alternate()
                                .width(Size::Px(56))
                                .height(Size::Px(56));
                        }
                    })
                    .gap(4);
                })
                .height(Size::Px(240))
                .a11y_name("Bag items");
                n.row(|n| {
                    n.label("Hand");
                    let held = state.slots[hand].map(Item::content);
                    n.slot(HAND, held, WEAPON)
                        .width(Size::Px(56))
                        .height(Size::Px(56))
                        .a11y_name(match state.slots[hand] {
                            Some(Item::Stone) => "Hand: Stone",
                            Some(Item::Herb(_)) => "Hand: Herb",
                            Some(Item::Coins(_)) => "Hand: Coins",
                            None => "Hand: Empty",
                        });
                    n.spacer().width(Size::Fill(1));
                    n.button(CLOSE, "Close");
                })
                .gap(8)
                .width(Size::Fill(1));
            })
            .class("dialog")
            .gap(12)
            .padding([16, 16, 16, 16]);
        });
    }

    fn confirm(state: &TacticsState, ask: Ask, ui: &mut UiTree) {
        let question = match ask {
            Ask::Attack(foe) => format!("Attack {}?", state.units[foe].name),
            Ask::EndTurn => "End the turn? The enemies move next.".to_string(),
        };
        ui.modal(CONFIRM, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.label(question).class("heading");
                n.row(|n| {
                    n.button(YES, "Yes");
                    n.button(NO, "No");
                })
                .gap(12)
                .justify(Justify::Center);
            })
            .class("dialog")
            .gap(16)
            .padding([20, 24, 20, 24]);
        });
    }
}

impl Game for Tactics {
    type Config = TacticsConfig;
    type State = TacticsState;
    const NAME: &'static str = "tactics";
    const TICK_RATE: u32 = 30;

    fn init(config: &TacticsConfig, _seed: u32) -> Result<TacticsState, ConfigError> {
        ConfigError::range("bag_slots", config.bag_slots, 1, 600)?;
        let mut slots = vec![None; usize::from(config.bag_slots) + 1];
        let first = [
            Some(Item::Herb(3)),
            Some(Item::Stone),
            Some(Item::Coins(40)),
        ];
        for (slot, item) in slots.iter_mut().zip(first) {
            *slot = item;
        }
        let units = vec![
            unit("Ada", [1, 1], 10, true),
            unit("Bo", [1, 3], 12, true),
            unit("Cy", [2, 4], 8, true),
            unit("Grub", [7, 2], 9, false),
            unit("Mire", [8, 4], 11, false),
        ];
        Ok(TacticsState {
            ui: UiState::default(),
            units,
            selected: None,
            confirm: None,
            turn: 1,
            slots,
            bag_open: false,
        })
    }

    fn announcements() -> &'static [Announcement] {
        ANNOUNCEMENTS
    }

    fn tick(state: &mut TacticsState, inputs: &Inputs, ctx: &mut TickCtx) {
        if let Some(event) = ui_tick::<Tactics>(state, inputs, ctx, |s| &mut s.ui) {
            state.on_event(event, ctx);
        }
    }

    fn hash(state: &TacticsState, h: &mut StateHasher) {
        state.ui.hash_into(h);
        for u in &state.units {
            h.write_i32(u.tile[0]);
            h.write_i32(u.tile[1]);
            h.write_u32(u32::from(u.hp) * 2 + u32::from(u.done));
        }
        h.write_u32(state.selected.map_or(0, |s| s as u32 + 1));
        let ask = match state.confirm {
            None => 0,
            Some(Ask::EndTurn) => 1,
            Some(Ask::Attack(foe)) => 2 + foe as u32,
        };
        h.write_u32(ask);
        h.write_u32(state.turn);
        for slot in &state.slots {
            let v = match slot {
                None => 0,
                Some(Item::Herb(n)) => 0x1_0000 + u32::from(*n),
                Some(Item::Stone) => 0x2_0000,
                Some(Item::Coins(n)) => 0x3_0000 + u32::from(*n),
            };
            h.write_u32(v);
        }
        h.write_u32(u32::from(state.bag_open));
    }

    fn draw(state: &TacticsState, out: &mut DrawList) {
        let half = Fx::ONE / Fx::from_int(2);
        let tile = Vec2Fx::new(half - Fx(2048), half - Fx(2048));
        for y in 0..BOARD[1] {
            for x in 0..BOARD[0] {
                let color = if (x + y) % 2 == 0 {
                    Color::Dim
                } else {
                    Color::Green
                };
                let center = tile_center([x, y]);
                let id = 1000 + (y * BOARD[0] + x) as u32;
                out.push(
                    id,
                    true,
                    DrawItem::Rect {
                        center,
                        half: tile,
                        color,
                    },
                );
            }
        }
        for (i, u) in state.units.iter().enumerate().filter(|(_, u)| u.hp > 0) {
            let center = tile_center(u.tile);
            if state.selected == Some(i) {
                let ring = DrawItem::Circle {
                    center,
                    radius: half,
                    color: Color::Yellow,
                };
                out.push(100 + i as u32, false, ring);
            }
            let sprite = if u.ally { HERO } else { DODGE_CHASER };
            let item = crate::sprite(center, Vec2Fx::new(half, half), sprite, 0, !u.ally, 1);
            out.push(1 + i as u32, false, item);
        }
    }

    fn view(_state: &TacticsState) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(4),
        }
    }

    fn ui(state: &TacticsState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(UNITS, Place::safe(Anchor::Bottom).offset(0, -16), |n| {
            n.row(|n| {
                for (i, u) in state.units.iter().enumerate().filter(|(_, u)| u.ally) {
                    n.button(pick(i), u.name)
                        .enabled(u.hp > 0)
                        .selected(state.selected == Some(i));
                }
                n.button(ITEMS, "Items");
                n.button(END_TURN, "End turn");
            })
            .class("panel")
            .gap(8)
            .padding([8, 8, 8, 8]);
        });
        ui.screen(BOARD_SCREEN, Place::screen(Anchor::TopLeft), |n| {
            for (i, u) in state.units.iter().enumerate().filter(|(_, u)| u.hp > 0) {
                let team = if u.ally { "Ally" } else { "Enemy" };
                let ready = if u.done { "done" } else { "ready" };
                n.element(board_unit(i), u.name)
                    .place(Place::world(tile_center(u.tile), Anchor::Center))
                    .width(Size::Px(90))
                    .height(Size::Px(90))
                    .a11y_role(A11yRole::Button)
                    .a11y_name(format!("{} ({team})", u.name))
                    .a11y_description(format!(
                        "HP {} of {}, tile {}, {}, {ready}",
                        u.hp, u.max_hp, u.tile[0], u.tile[1]
                    ));
            }
        });
        if let Some(me) = state.selected {
            ui.screen(PANEL, Place::safe(Anchor::TopLeft).offset(16, 16), |n| {
                Tactics::panel(state, me, n);
            });
            let beside = Place::world(tile_center(state.units[me].tile), Anchor::Left);
            ui.screen(ACTIONS, beside.offset(40, 0), |n| {
                Tactics::actions(state, me, n)
            });
        }
        if state.bag_open {
            Tactics::bag(state, ui);
        }
        if let Some(ask) = state.confirm {
            Tactics::confirm(state, ask, ui);
        }
        // Player one's directions, confirm and back drive the menus instead of reaching the game.
        ui.capture_navigation(true);
    }
}
