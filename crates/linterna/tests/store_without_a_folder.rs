//! Without a folder nothing can be recorded, so a purchase is given to the player and not finished with the store,
//! which then delivers it again.

use linterna::prelude::*;
use linterna::store::{
    Product, Purchases, StoreAnswer, StoreBackend, StoreRequest, TransactionId, price, title,
};
use std::sync::{Arc, Mutex};

struct Stall;

static PRODUCTS: [Product; 1] = [Product::unlock("full", "Full game", "")];

impl Game for Stall {
    type Config = ();
    type State = Purchases;
    const NAME: &'static str = "stall";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<Purchases, ConfigError> {
        Ok(Purchases::default())
    }
    fn tick(state: &mut Purchases, inputs: &Inputs, _: &mut TickCtx) {
        state.update(inputs);
    }
    fn hash(state: &Purchases, h: &mut StateHasher) {
        state.hash_into(h);
    }
    fn draw(_: &Purchases, _: &mut DrawList) {}
    fn view(_: &Purchases) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
    fn products() -> &'static [Product] {
        &PRODUCTS
    }
}

/// Delivers one purchase, and notes whether it was finished.
struct Delivery(Vec<StoreAnswer>, Arc<Mutex<bool>>);

impl StoreBackend for Delivery {
    fn id(&self) -> String {
        "delivery".into()
    }
    fn begin(&mut self, request: StoreRequest) {
        if matches!(request, StoreRequest::Finish(_)) {
            *self.1.lock().unwrap() = true;
        }
    }
    fn poll(&mut self) -> Option<StoreAnswer> {
        self.0.pop()
    }
}

#[test]
fn a_purchase_that_cannot_be_recorded_is_not_finished() {
    let finished = Arc::default();
    let paid = StoreAnswer::Bought {
        product: "full".into(),
        transaction: TransactionId("T1".into()),
        quantity: 1,
    };
    let mut services = linterna::play::<Stall>(())
        .progress_saves(None)
        .store(Delivery(vec![paid], Arc::clone(&finished)))
        .take_services()
        .unwrap();
    let mut session = Session::<Stall>::new((), 1, 60).unwrap();
    for now_ms in 0..20 {
        session.step(&Inputs {
            signal: services.next(now_ms),
            ..Inputs::default()
        });
    }
    assert!(session.state().owns(0));
    assert!(!*finished.lock().unwrap());
    assert!(services.problems().iter().any(|p| p.contains("folder")));
}

#[test]
fn a_shop_of_its_own_finds_prices_beside_the_products() {
    assert_ne!(price::<Stall>(0), title::<Stall>(0));
}
