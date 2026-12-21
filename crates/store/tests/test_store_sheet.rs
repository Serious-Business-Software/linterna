//! The pretend store's own sheets: one asks how a purchase should end, and "manage" opens one that undoes purchases,
//! so a developer can try every ending in a running game.

mod support;

use game::purchases::{self, Purchases};
use game::save::MemoryStore;
use game::{Event, Inputs};
use services::ServiceHost;
use store::{StoreService, TestStore};
use support::{CLUB, FULL, GEMS, NOW, PRODUCTS};

struct Play {
    host: ServiceHost,
    game: Purchases,
}

impl Play {
    fn new() -> Play {
        let service =
            StoreService::new("game", &PRODUCTS, TestStore::new(), MemoryStore::default());
        let mut host = ServiceHost::new();
        host.add(Box::new(service));
        let game = Purchases::default();
        let mut play = Play { host, game };
        play.run();
        play
    }

    fn run(&mut self) {
        while let Some(signal) = self.host.next(NOW) {
            self.game.update(&Inputs {
                signal: Some(signal),
                ..Inputs::default()
            });
        }
    }

    fn ask(&mut self, kind: &'static str, id: u32) {
        self.host.events(&[Event { kind, id, value: 0 }], NOW);
        self.run();
    }

    fn choices(&self) -> Vec<String> {
        self.host.sheet().map_or(Vec::new(), |sheet| sheet.choices)
    }

    fn choose(&mut self, choice: &str) {
        let choices = self.choices();
        let at = choices.iter().position(|c| c == choice);
        self.host
            .choose(at.unwrap_or_else(|| panic!("{choice} is not in {choices:?}")));
        self.run();
    }

    fn buy(&mut self, product: u32) {
        self.ask(purchases::BUY, product);
        self.choose("Buy");
    }
}

#[test]
fn a_purchase_opens_a_sheet_that_says_no_money_is_taken() {
    let mut play = Play::new();
    assert_eq!(play.host.sheet(), None);
    play.ask(purchases::BUY, FULL);
    let sheet = play.host.sheet().unwrap();
    assert_eq!(sheet.title, "Pretend store");
    assert!(sheet.lines[0].contains("Full game") && sheet.lines[0].contains("$0.99"));
    assert!(sheet.lines[1].contains("No money"));
    assert_eq!(sheet.choices, ["Buy", "Cancel", "Leave pending", "Fail"]);
    play.choose("Buy");
    assert_eq!(play.host.sheet(), None);
    assert!(play.game.owns(FULL));
}

#[test]
fn every_other_choice_ends_the_purchase_without_giving_anything() {
    for choice in ["Cancel", "Leave pending", "Fail"] {
        let mut play = Play::new();
        play.ask(purchases::BUY, FULL);
        play.choose(choice);
        assert_eq!(play.host.sheet(), None);
        assert!(!play.game.busy() && !play.game.owns(FULL), "{choice}");
    }
}

#[test]
fn managing_undoes_purchases() {
    let mut play = Play::new();
    for product in [FULL, CLUB, GEMS] {
        play.buy(product);
    }
    play.ask(purchases::MANAGE, 0);
    assert_eq!(
        play.choices(),
        ["Refund Full game", "Refund Gems", "End Club", "Close"]
    );
    play.choose("Refund Full game");
    play.choose("Refund Gems");
    play.choose("End Club");
    assert!(!play.game.owns(FULL) && !play.game.owns(CLUB));
    assert_eq!(play.game.balance(GEMS), 0);
    assert_eq!(play.choices(), ["Close"]);
    play.choose("Close");
    assert_eq!(play.host.sheet(), None);
}

#[test]
fn managing_approves_what_was_left_pending() {
    let mut play = Play::new();
    play.ask(purchases::BUY, FULL);
    play.choose("Leave pending");
    play.ask(purchases::MANAGE, 0);
    play.choose("Approve what is pending");
    assert!(play.game.owns(FULL));
}

#[test]
fn a_choice_that_is_not_there_does_nothing() {
    let mut play = Play::new();
    play.host.choose(0);
    play.ask(purchases::BUY, FULL);
    play.host.choose(9);
    assert!(play.host.sheet().is_some());
}
