//! What a game sells and what the player owns (HS). A game lists its [`Product`]s in
//! [`Game::products`](crate::Game::products). Products are named by their index in the list, which replays and saves
//! hold, so a shipped list only grows: mark one that is no longer sold [`Product::retired`] and leave it in its place.

mod owned;

use crate::prelude::*;
pub use owned::*;

use crate::widget::TextRef;
use crate::{ConfigError, Game};
use alloc::collections::BTreeSet;

/// How a product is bought and kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductKind {
    /// Bought once and owned for good.
    Unlock,
    /// Bought as often as the player likes and used up by spending it.
    Consumable,
    /// Owned while it is paid for. A player has at most one subscription of a `group` at a time.
    Subscription { group: &'static str, period: Period },
}

/// How often a subscription renews.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Week,
    Month,
    Quarter,
    HalfYear,
    Year,
}

/// One thing a game sells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Product {
    /// The name every store knows it by: 1 to 40 of `a` to `z`, `0` to `9` and `_`, starting with a letter. It must
    /// never change once shipped.
    pub id: &'static str,
    /// The name a player sees.
    pub title: &'static str,
    /// What the player gets.
    pub about: &'static str,
    pub kind: ProductKind,
    /// The price tests, screenshots and the pretend store show. Real prices come from the store.
    pub test_price: &'static str,
    /// Whether it is no longer sold. Players who own it keep it.
    pub retired: bool,
}

impl Product {
    /// Something bought once and owned for good, such as the full game.
    pub const fn unlock(id: &'static str, title: &'static str, about: &'static str) -> Product {
        Product::new(id, title, about, ProductKind::Unlock)
    }

    /// Something used up, such as a pack of gems. A game that sells one must set
    /// [`Game::LAUNCH_CONTEXT`](crate::Game::LAUNCH_CONTEXT) and keep what the player gets for it in its profile.
    pub const fn consumable(id: &'static str, title: &'static str, about: &'static str) -> Product {
        Product::new(id, title, about, ProductKind::Consumable)
    }

    /// Something owned while it is paid for, renewed every `period`.
    pub const fn subscription(
        id: &'static str,
        group: &'static str,
        period: Period,
        title: &'static str,
        about: &'static str,
    ) -> Product {
        Product::new(
            id,
            title,
            about,
            ProductKind::Subscription { group, period },
        )
    }

    /// The same product with the price to show where there is no real store, such as `$4.99`.
    pub const fn test_price(mut self, price: &'static str) -> Product {
        self.test_price = price;
        self
    }

    /// The same product, no longer sold.
    pub const fn retired(mut self) -> Product {
        self.retired = true;
        self
    }

    const fn new(
        id: &'static str,
        title: &'static str,
        about: &'static str,
        kind: ProductKind,
    ) -> Product {
        Product {
            id,
            title,
            about,
            kind,
            test_price: "$0.99",
            retired: false,
        }
    }
}

/// Checks a game's product list; hosts call it before they start the game.
pub fn check<G: Game>() -> Result<(), ConfigError> {
    let mut seen = BTreeSet::new();
    for product in G::products() {
        let wrong = |problem: &str| {
            Err(ConfigError::Invalid {
                field: format!("product {:?}", product.id),
                problem: problem.into(),
            })
        };
        let id = product.id.as_bytes();
        let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_';
        if !id.first().is_some_and(u8::is_ascii_lowercase) || id.len() > 40 || !id.iter().all(plain)
        {
            return wrong(
                "the id must be 1 to 40 lower-case letters, digits and `_`, starting with a letter",
            );
        }
        if !seen.insert(product.id) {
            return wrong("the id is used twice");
        }
        if product.kind == ProductKind::Consumable && !G::LAUNCH_CONTEXT {
            return wrong(
                "a consumable needs Game::LAUNCH_CONTEXT, so that what it buys is kept in the player's profile \
                 and not in a save (a game inside Shell has no profile)",
            );
        }
    }
    Ok(())
}

/// The price of the product at `index` for a widget, as the store writes it: `n.button(BUY, price::<MyGame>(0))`. It
/// is filled in on the screen only, so a tick never sees it. Three dots until the store has answered, and the
/// product's `test_price` where there is no store to ask, as in a test or a screenshot.
pub fn price<G: Game>(index: u32) -> TextRef {
    text::<G>(PRICE, index, |p| [p.test_price, "..."])
}

/// The product's title for a widget: the store's, in the player's language, or the list's until it has answered.
pub fn title<G: Game>(index: u32) -> TextRef {
    text::<G>(TITLE, index, |p| [p.title, p.title])
}

fn text<G: Game>(
    key: &'static str,
    id: u32,
    stand_ins: impl FnOnce(&Product) -> [&'static str; 2],
) -> TextRef {
    let product = G::products().get(id as usize);
    let [test, meanwhile] = product.map_or([""; 2], stand_ins).map(String::from);
    TextRef::Service {
        key,
        id,
        test,
        meanwhile,
    }
}

impl crate::progress::DrawCtx<'_> {
    /// [`price`] for a game that draws its own text in `Game::draw_with`.
    pub fn price<G: Game>(&self, index: u32) -> String {
        self.service_text(&price::<G>(index))
    }
}
