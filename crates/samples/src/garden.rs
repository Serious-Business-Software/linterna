//! Garden: a small game that sells things (HS). Watering grows petals. The shop sells a night garden (an unlock),
//! plant food that grows ten petals at once (a consumable) and a garden club that doubles every watering (a
//! subscription). Run it with `cargo run -p samples --bin garden`: a debug build sells through the pretend store,
//! which takes no money and asks how each purchase should end.

use linterna::game::launch::LaunchContext;
use linterna::game::widget::{Node, UiEvent};
use linterna::game::{FillShape, Rgba};
use linterna::prelude::*;
use linterna::store::ui::{Words, handle, panel};
use linterna::store::{Period, Product, Purchases};
use serde::{Deserialize, Serialize};

pub const WATER: WidgetId = WidgetId::of("garden.water", 0);
pub const FEED: WidgetId = WidgetId::of("garden.feed", 0);
pub const NIGHT_SKY: WidgetId = WidgetId::of("garden.night", 0);
pub const SHOP: WidgetId = WidgetId::of("garden.shop", 0);
pub const CLOSE: WidgetId = WidgetId::of("garden.close", 0);

/// What the garden sells. Saves and replays hold the places in this list, so it only ever grows at the end.
pub static PRODUCTS: [Product; 3] = [
    Product::unlock(
        "night_garden",
        "Night garden",
        "Watch your flowers under the stars.",
    )
    .test_price("$2.99"),
    Product::consumable("plant_food", "Plant food", "Grows ten petals at once.")
        .test_price("$0.99"),
    Product::subscription(
        "garden_club",
        "club",
        Period::Month,
        "Garden club",
        "Every watering counts twice.",
    )
    .test_price("$1.99"),
];
pub const NIGHT: u32 = 0;
pub const FOOD: u32 = 1;
pub const CLUB: u32 = 2;

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GardenConfig {}

/// What outlives a session. Petals grown with plant food belong here and not in a save, or loading an older save
/// would lose the petals and not give the plant food back.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub petals: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct GardenState {
    pub profile: Profile,
    pub store: Purchases,
    pub night: bool,
    pub shop_open: bool,
    /// What became of the last purchase, while the shop is open.
    pub said: Option<linterna::store::Outcome>,
    pub ui: UiState,
}

impl GardenState {
    fn on_event(&mut self, event: &UiEvent, ctx: &mut TickCtx) {
        if self.shop_open && handle(&mut self.store, event, ctx) {
            self.said = None;
            return;
        }
        match *event {
            UiEvent::Activated(WATER) => {
                self.grow(if self.store.owns(CLUB) { 2 } else { 1 }, ctx);
            }
            UiEvent::Activated(FEED) if self.store.spend(ctx, FOOD, 1) => self.grow(10, ctx),
            UiEvent::Changed {
                id: NIGHT_SKY,
                value,
            } => self.night = value != 0,
            UiEvent::Activated(SHOP) => (self.shop_open, self.said) = (true, None),
            UiEvent::Activated(CLOSE) | UiEvent::Back { .. } => self.shop_open = false,
            _ => {}
        }
    }

    fn grow(&mut self, petals: u32, ctx: &mut TickCtx) {
        self.profile.petals = self.profile.petals.saturating_add(petals);
        ctx.save_profile();
    }

    /// Whether the night garden shows: it is owned, and the player turned it on.
    pub fn is_night(&self) -> bool {
        self.night && self.store.owns(NIGHT)
    }
}

pub struct Garden;

impl Game for Garden {
    type Config = GardenConfig;
    type State = GardenState;
    const NAME: &'static str = "garden";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &GardenConfig, seed: u32) -> Result<GardenState, ConfigError> {
        Garden::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(
        _: &GardenConfig,
        _: u32,
        launch: &LaunchContext,
    ) -> Result<GardenState, ConfigError> {
        let saved = launch.profile.as_ref();
        let petals = saved.and_then(|p| p["petals"].as_u64()).unwrap_or(0);
        Ok(GardenState {
            profile: Profile {
                petals: u32::try_from(petals).unwrap_or(u32::MAX),
            },
            store: Purchases::default(),
            night: false,
            shop_open: false,
            said: None,
            ui: UiState::default(),
        })
    }

    fn profile(state: &GardenState) -> Option<serde_json::Value> {
        Some(serde_json::json!(state.profile))
    }

    fn products() -> &'static [Product] {
        &PRODUCTS
    }

    fn tick(state: &mut GardenState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.store.update(inputs);
        if let Some(result) = state.store.result() {
            state.said = Some(result.outcome);
        }
        if let Some(event) = ui_tick::<Garden>(state, inputs, ctx, |s| &mut s.ui) {
            state.on_event(&event, ctx);
        }
    }

    fn hash(state: &GardenState, h: &mut StateHasher) {
        h.write_u32(state.profile.petals);
        state.store.hash_into(h);
        h.write_u32(u32::from(state.night) | u32::from(state.shop_open) << 1);
        h.write_u32(state.said.map_or(0, |o| o.code() as u32));
        state.ui.hash_into(h);
    }

    fn draw(state: &GardenState, out: &mut DrawList) {
        let night = state.is_night();
        let (sky, ground) = match night {
            true => (Rgba::rgb(16, 20, 48), Rgba::rgb(20, 48, 40)),
            false => (Rgba::rgb(150, 206, 240), Rgba::rgb(96, 160, 84)),
        };
        fill(out, 1, [640, 260], [900, 300], sky, FillShape::Rect);
        fill(out, 2, [640, 640], [900, 100], ground, FillShape::Rect);
        for i in 0..if night { 24 } else { 0 } {
            let at = [(i * 211) % 1280, 30 + (i * 97) % 380];
            fill(
                out,
                10 + i as u32,
                at,
                [2, 2],
                Rgba::rgb(250, 246, 210),
                FillShape::Ellipse,
            );
        }
        fill(
            out,
            3,
            [640, 480],
            [5, 90],
            Rgba::rgb(60, 120, 60),
            FillShape::Rect,
        );
        // Up to twelve petals of the flower that is growing, on a ring.
        const RING: [[i32; 2]; 12] = [
            [0, -60],
            [30, -52],
            [52, -30],
            [60, 0],
            [52, 30],
            [30, 52],
            [0, 60],
            [-30, 52],
            [-52, 30],
            [-60, 0],
            [-52, -30],
            [-30, -52],
        ];
        let grown = match state.profile.petals {
            0 => 0,
            n => (n - 1) % 12 + 1,
        };
        for (i, [x, y]) in RING.into_iter().enumerate().take(grown as usize) {
            let pink = Rgba::rgb(236, 120, 160);
            fill(
                out,
                40 + i as u32,
                [640 + x, 380 + y],
                [24, 24],
                pink,
                FillShape::Ellipse,
            );
        }
        fill(
            out,
            60,
            [640, 380],
            [30, 30],
            Rgba::rgb(250, 208, 90),
            FillShape::Ellipse,
        );
    }

    fn view(_: &GardenState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn ui(state: &GardenState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        let hud = Place::safe(Anchor::TopLeft).offset(24, 24);
        ui.screen(WidgetId::of("garden.hud", 0), hud, |n| {
            n.label(format!("Petals {}", state.profile.petals))
                .class("heading");
        });
        let bar = Place::safe(Anchor::Bottom).offset(0, -24);
        ui.screen(WidgetId::of("garden.bar", 0), bar, |n| {
            n.row(|n| {
                n.button(WATER, "Water");
                let food = state.store.balance(FOOD);
                n.button(FEED, format!("Plant food ({food})"))
                    .enabled(food > 0);
                if state.store.owns(NIGHT) {
                    n.toggle(NIGHT_SKY, "Night", state.night);
                }
                n.button(SHOP, "Shop");
            })
            .gap(12);
        });
        if state.shop_open {
            ui.modal(
                WidgetId::of("garden.shop.screen", 0),
                Place::safe(Anchor::Center),
                |n| {
                    n.column(|n| shop(n, state))
                        .class("dialog")
                        .gap(16)
                        .padding([20, 24, 20, 24]);
                },
            );
        }
    }
}

fn shop(n: &mut Node, state: &GardenState) {
    n.label("Shop").class("heading");
    panel::<Garden>(n, &state.store);
    let said = state
        .said
        .and_then(|outcome| Words::default().outcome(outcome));
    if let Some(said) = said {
        n.label(said);
    }
    n.button(CLOSE, "Close");
}

fn fill(out: &mut DrawList, id: u32, at: [i32; 2], half: [i32; 2], color: Rgba, shape: FillShape) {
    let item = DrawItem::Fill {
        center: WorldPos::from_units(Fx::from_int(at[0]), Fx::from_int(at[1])),
        half: Vec2Fx::new(Fx::from_int(half[0]), Fx::from_int(half[1])),
        shape,
        color,
        layer: 0,
    };
    out.push_in(Space::Screen, id, true, item);
}
