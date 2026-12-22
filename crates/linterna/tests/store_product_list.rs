//! A game's product list as JSON, which is how `cargo xtask store` reads it from the game's own binary (HS-15a). A
//! list that breaks the rules is refused by name.

use linterna::prelude::*;
use linterna::store::{Period, Product, products_json};

struct Shop;

static PRODUCTS_SHOP: [Product; 2] = [
    Product::unlock("full", "Full game", "Every level.").test_price("$4.99"),
    Product::subscription("club_year", "club", Period::Year, "Club", "New levels.").retired(),
];

impl Game for Shop {
    type Config = ();
    type State = u8;
    const NAME: &'static str = "stall";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<u8, ConfigError> {
        Ok(0)
    }
    fn tick(_: &mut u8, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &u8, h: &mut StateHasher) {
        h.write_u32(u32::from(*state));
    }
    fn draw(_: &u8, _: &mut DrawList) {}
    fn view(_: &u8) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
    fn products() -> &'static [Product] {
        &PRODUCTS_SHOP
    }
}

struct Wrong;

static PRODUCTS_WRONG: [Product; 1] = [Product::unlock("Full", "Full game", "")];

impl Game for Wrong {
    type Config = ();
    type State = u8;
    const NAME: &'static str = "stall";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<u8, ConfigError> {
        Ok(0)
    }
    fn tick(_: &mut u8, _: &Inputs, _: &mut TickCtx) {}
    fn hash(state: &u8, h: &mut StateHasher) {
        h.write_u32(u32::from(*state));
    }
    fn draw(_: &u8, _: &mut DrawList) {}
    fn view(_: &u8) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
    fn products() -> &'static [Product] {
        &PRODUCTS_WRONG
    }
}

#[test]
fn the_list_says_what_each_product_is() {
    let json: serde_json::Value = serde_json::from_str(&products_json::<Shop>().unwrap()).unwrap();
    assert_eq!(
        json,
        serde_json::json!([
            {"id": "full", "title": "Full game", "about": "Every level.", "kind": "unlock",
             "group": null, "period": null, "test_price": "$4.99", "retired": false},
            {"id": "club_year", "title": "Club", "about": "New levels.", "kind": "subscription",
             "group": "club", "period": "year", "test_price": "$0.99", "retired": true},
        ])
    );
}

#[test]
fn a_list_that_breaks_the_rules_is_refused_by_name() {
    let why = products_json::<Wrong>().unwrap_err().to_string();
    assert!(why.contains("\"Full\""), "{why}");
}
