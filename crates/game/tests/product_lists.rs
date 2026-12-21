//! `Game::products` is checked before a game starts: a wrong id, a repeated one, or a consumable in a game that has
//! no profile to keep what it buys is an error that names the product.

use game::purchases::{self, Period, Product, ProductKind};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};

/// A game that sells list `LIST` and has a profile when `PROFILE`.
struct Sells<const LIST: usize, const PROFILE: bool>;

static LISTS: [&[Product]; 6] = [
    &[],
    &[
        Product::unlock("full_game", "Full game", "Every level."),
        Product::subscription("club_1", "club", Period::Year, "Club", "New levels."),
        Product::unlock("old", "Old", "No longer sold.").retired(),
    ],
    &[Product::consumable("gems_100", "100 gems", "For the shop.").test_price("$1.99")],
    &[Product::unlock("1up", "", "")],
    &[Product::unlock("a", "", ""), Product::unlock("a", "", "")],
    &[Product::unlock("Full.Game", "", "")],
];

impl<const LIST: usize, const PROFILE: bool> Game for Sells<LIST, PROFILE> {
    type Config = ();
    type State = ();
    const NAME: &'static str = "sells";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = PROFILE;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(9),
        }
    }
    fn products() -> &'static [Product] {
        LISTS[LIST]
    }
}

fn problem<G: Game>() -> String {
    purchases::check::<G>().unwrap_err().to_string()
}

#[test]
fn good_lists_pass() {
    assert!(purchases::check::<Sells<0, false>>().is_ok());
    assert!(purchases::check::<Sells<1, false>>().is_ok());
    assert!(purchases::check::<Sells<2, true>>().is_ok());
}

#[test]
fn a_consumable_needs_a_profile() {
    let problem = problem::<Sells<2, false>>();
    assert!(
        problem.contains("gems_100") && problem.contains("LAUNCH_CONTEXT"),
        "{problem}"
    );
}

#[test]
fn ids_are_plain_and_used_once() {
    assert!(problem::<Sells<3, false>>().contains("1up"));
    assert!(problem::<Sells<4, false>>().contains("twice"));
    assert!(problem::<Sells<5, false>>().contains("Full.Game"));
}

#[test]
fn products_say_what_they_are() {
    let [full, club, old] = LISTS[1] else {
        panic!("three products")
    };
    assert_eq!(full.kind, ProductKind::Unlock);
    assert_eq!(
        club.kind,
        ProductKind::Subscription {
            group: "club",
            period: Period::Year
        }
    );
    assert!(old.retired && !full.retired);
    assert_eq!(LISTS[2][0].test_price, "$1.99");
}
