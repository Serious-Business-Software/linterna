//! A ready-made shop for a game's own widgets: everything it sells with the store's prices, what the player owns, and
//! the Restore and Manage buttons the stores ask for. The game places [`panel`] in a screen of its own and passes its
//! UI events to [`handle`].

use game::purchases::{Outcome, Period, Product, ProductKind, Purchases, price, title};
use game::widget::{Anchor, Justify, Node, Size, TextRef, UiEvent};
use game::{Game, TickCtx, WidgetId};

/// The button that brings back earlier purchases. Apple requires one, and it is there whatever the store's state.
pub const RESTORE: WidgetId = WidgetId::of("store.restore", 0);
/// The button that opens the store's own screen for a subscription.
pub const MANAGE: WidgetId = WidgetId::of("store.manage", 0);

/// The button that buys the product at `index`, for a game that lays out a shop of its own.
pub const fn buy(index: u32) -> WidgetId {
    WidgetId::of("store.buy", index)
}

/// The panel's own words, in English by default. A game in other languages gives string keys (`t("shop.restore")`).
/// Titles come from the store in the player's language; what a product is `about` comes from the game's list.
#[derive(Clone, Debug)]
pub struct Words {
    pub restore: TextRef,
    pub manage: TextRef,
    pub owned: TextRef,
    pub active: TextRef,
    /// Shown while nothing can be bought.
    pub unavailable: TextRef,
    /// Shown while a purchase or a restore is under way.
    pub busy: TextRef,
    /// Shown under a consumable, whose balance no store brings back.
    pub this_device: TextRef,
    /// How often a subscription is paid, and that it goes on.
    pub every: fn(Period) -> TextRef,
    /// How many of a consumable are left.
    pub balance: fn(u32) -> TextRef,
    /// What a screen reader calls a product's button.
    pub name: fn(&Product) -> TextRef,
}

impl Default for Words {
    fn default() -> Words {
        Words {
            restore: "Restore purchases".into(),
            manage: "Manage subscription".into(),
            owned: "Owned".into(),
            active: "Active".into(),
            unavailable: "The store is not available right now.".into(),
            busy: "One moment...".into(),
            this_device: "Kept only on this device.".into(),
            every: |period| {
                let every = match period {
                    Period::Week => "every week",
                    Period::Month => "every month",
                    Period::Quarter => "every 3 months",
                    Period::HalfYear => "every 6 months",
                    Period::Year => "every year",
                };
                format!("Renews {every} until you cancel").into()
            },
            balance: |left| format!("You have {left}").into(),
            name: |product| {
                match product.kind {
                    ProductKind::Subscription { .. } => format!("Subscribe to {}", product.title),
                    _ => format!("Buy {}", product.title),
                }
                .into()
            },
        }
    }
}

impl Words {
    /// What to tell the player about how a purchase or a restore ended; `None` when nothing needs saying.
    pub fn outcome(&self, outcome: Outcome) -> Option<TextRef> {
        Some(match outcome {
            Outcome::Cancelled => return None,
            Outcome::Purchased => "Thank you! It is yours.".into(),
            Outcome::Restored => "Your purchases are back.".into(),
            Outcome::NothingToRestore => "There is nothing to restore.".into(),
            Outcome::Pending => "It is yours as soon as the purchase is approved.".into(),
            Outcome::Failed => "That did not work, and you have not been charged.".into(),
            Outcome::Unavailable => self.unavailable.clone(),
        })
    }
}

/// Adds the whole shop to `n`: `ui.screen(SHOP, place, |n| panel::<MyGame>(n, &state.store))`.
pub fn panel<G: Game>(n: &mut Node, store: &Purchases) {
    panel_with::<G>(n, store, &Words::default());
}

/// [`panel`] with the game's own words.
pub fn panel_with<G: Game>(n: &mut Node, store: &Purchases, words: &Words) {
    let idle = store.open() && !store.busy();
    n.column(|n| {
        for (index, p) in (0..).zip(G::products()).filter(|(_, p)| !p.retired) {
            n.row(|n| product::<G>(n, store, words, index, p))
                .gap(24)
                .align(Anchor::Left);
        }
        if store.busy() {
            n.label(words.busy.clone());
        } else if store.ready() && !store.open() {
            n.label(words.unavailable.clone());
        }
        n.row(|n| {
            n.button(RESTORE, words.restore.clone()).enabled(idle);
            if G::products().iter().any(is_subscription) {
                n.button(MANAGE, words.manage.clone()).enabled(store.open());
            }
        })
        .gap(12)
        .justify(Justify::Center);
    })
    .gap(20);
}

fn is_subscription(product: &Product) -> bool {
    matches!(product.kind, ProductKind::Subscription { .. })
}

/// One product: what it is on the left, and its button on the right.
fn product<G: Game>(n: &mut Node, store: &Purchases, words: &Words, index: u32, p: &Product) {
    n.column(|n| {
        n.label(title::<G>(index)).class("heading");
        if !p.about.is_empty() {
            n.label(p.about);
        }
        match p.kind {
            ProductKind::Unlock => {}
            ProductKind::Subscription { period, .. } => {
                n.label((words.every)(period));
            }
            ProductKind::Consumable => {
                n.label((words.balance)(store.balance(index)));
                n.label(words.this_device.clone());
            }
        }
    })
    .gap(4)
    .width(Size::Px(420));
    let owned = store.owns(index);
    let label = match owned {
        true if is_subscription(p) => words.active.clone(),
        true => words.owned.clone(),
        false => price::<G>(index),
    };
    n.button(buy(index), label.clone())
        .enabled(store.open() && !store.busy() && !owned)
        .width(Size::Px(200))
        .a11y_name((words.name)(p))
        .a11y_value(label);
}

/// Acts on the shop's buttons; false when the event belongs to another widget of the game.
pub fn handle(store: &mut Purchases, event: &UiEvent, ctx: &mut TickCtx) -> bool {
    let UiEvent::Activated(id) = event else {
        return false;
    };
    match *id {
        RESTORE => store.restore(ctx),
        MANAGE => store.manage(ctx),
        // An id is a hash of the index, so the product is found by looking.
        id => match (0..MAX_PRODUCTS).find(|&index| buy(index) == id) {
            Some(index) => store.buy(ctx, index),
            None => return false,
        },
    }
    true
}

/// As many products as [`handle`] knows the buttons of.
const MAX_PRODUCTS: u32 = 256;
