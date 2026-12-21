//! The garden sample sells an unlock, a consumable and a subscription through the pretend store: a whole shop visit,
//! driven the way a window drives it.

use linterna::game::launch::LaunchContext;
use linterna::prelude::*;
use linterna::services::ServiceHost;
use linterna::store::{Outcome, TestStore, ui};
use samples::garden::*;

/// A garden and its services, without a window.
struct Visit {
    session: Session<Garden>,
    services: ServiceHost,
}

impl Visit {
    fn new(store: &TestStore, profile: Option<serde_json::Value>) -> Visit {
        let launch = LaunchContext {
            profile,
            ..LaunchContext::default()
        };
        let config = serde_json::json!({});
        let mut builder = linterna::play::<Garden>(GardenConfig::default())
            .progress_saves(None)
            .store(store.clone());
        let mut visit = Visit {
            session: Session::from_json_launched(config, 1, Some(launch), 60).unwrap(),
            services: builder.take_services().unwrap(),
        };
        visit.wait();
        visit
    }

    fn step(&mut self, ui: Option<UiAction>) {
        let inputs = Inputs {
            ui,
            signal: self.services.next(1_000_000),
            ..Inputs::default()
        };
        self.session.step(&inputs);
        assert_eq!(self.session.ui_rejection(), None, "{ui:?}");
        self.services.events(self.session.events(), 1_000_000);
    }

    fn wait(&mut self) {
        (0..12).for_each(|_| self.step(None));
    }

    fn press(&mut self, id: WidgetId) {
        self.step(Some(UiAction::Activate(id)));
        self.wait();
    }

    fn garden(&self) -> &GardenState {
        self.session.state()
    }

    fn shows(&self, text: &str) -> bool {
        UiTree::of::<Garden>(self.garden())
            .describe()
            .contains(text)
    }
}

#[test]
fn a_visit_to_the_shop() {
    let store = TestStore::new().answering(Outcome::Purchased);
    let mut visit = Visit::new(&store, None);
    visit.press(WATER);
    assert_eq!(visit.garden().profile.petals, 1);

    visit.press(SHOP);
    for product in [NIGHT, FOOD, CLUB] {
        visit.press(ui::buy(product));
        assert_eq!(visit.garden().said, Some(Outcome::Purchased));
    }
    assert!(visit.shows("Thank you"));
    visit.press(CLOSE);

    visit.press(WATER);
    assert_eq!(
        visit.garden().profile.petals,
        3,
        "the club doubles a watering"
    );
    visit.press(FEED);
    assert_eq!(visit.garden().profile.petals, 13);
    assert_eq!(visit.garden().store.balance(FOOD), 0);
    visit.step(Some(UiAction::Set(NIGHT_SKY, 1)));
    assert!(visit.garden().is_night());

    let record = visit.session.record();
    let mut again = Session::<Garden>::from_json_launched(
        serde_json::json!({}),
        1,
        Some(LaunchContext::default()),
        60,
    )
    .unwrap();
    for inputs in &record.inputs {
        again.step(inputs);
    }
    assert_eq!(again.hash(), visit.session.hash(), "without any store");
}

#[test]
fn the_next_session_owns_what_was_bought_and_a_refund_ends_it() {
    let store = TestStore::new().answering(Outcome::Purchased);
    let mut visit = Visit::new(&store, None);
    visit.press(SHOP);
    visit.press(ui::buy(NIGHT));
    let profile = Garden::profile(visit.garden());

    let visit = Visit::new(&store, profile);
    assert!(visit.garden().store.owns(NIGHT));
    store.refund("night_garden");
    let visit = Visit::new(&store, None);
    assert!(!visit.garden().store.owns(NIGHT) && !visit.garden().is_night());
}

#[test]
fn petals_come_back_from_the_profile() {
    let visit = Visit::new(&TestStore::new(), Some(serde_json::json!({"petals": 41})));
    assert_eq!(visit.garden().profile.petals, 41);
    assert!(visit.shows("Petals 41"));
}

#[test]
fn a_restore_with_nothing_to_bring_back_says_so() {
    let mut visit = Visit::new(&TestStore::new(), None);
    visit.press(SHOP);
    visit.press(ui::RESTORE);
    assert!(visit.shows("nothing to restore"));
}
