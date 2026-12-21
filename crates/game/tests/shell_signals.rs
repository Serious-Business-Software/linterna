//! `Shell` runs the game inside it only while playing and replaces its state on a new run, so it passes a host's
//! signals on: a run hears everything it missed when it starts or resumes, and watching a run again asks for nothing.

use game::purchases::{self, Outcome, Product, Purchases};
use game::session::Session;
use game::{
    ConfigError, DrawList, Event, Game, Inputs, RunEnd, Shell, ShellPhase, Signal, SignalKind,
    StateHasher, TickCtx, View, buttons,
};

/// Sells two unlocks: Action buys the first, and Secondary ends the run.
struct Shop;

#[derive(Clone, serde::Serialize)]
struct ShopState {
    store: Purchases,
    results: u32,
    over: bool,
}

static PRODUCTS: [Product; 2] = [
    Product::unlock("full", "", ""),
    Product::unlock("more", "", ""),
];

impl Game for Shop {
    type Config = ();
    type State = ShopState;
    const NAME: &'static str = "shop";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<ShopState, ConfigError> {
        Ok(ShopState {
            store: Purchases::default(),
            results: 0,
            over: false,
        })
    }

    fn tick(state: &mut ShopState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.store.update(inputs);
        state.results += u32::from(state.store.result().is_some());
        let held = inputs.players[0].buttons;
        if held & buttons::ACTION != 0 {
            state.store.buy(ctx, 0);
            ctx.emit("pressed", 0, 0);
        }
        state.over = held & buttons::SECONDARY != 0;
    }

    fn hash(state: &ShopState, h: &mut StateHasher) {
        state.store.hash_into(h);
        h.write_u32(state.results);
    }

    fn draw(_: &ShopState, _: &mut DrawList) {}

    fn view(_: &ShopState) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(9),
        }
    }

    fn run_end(state: &ShopState) -> Option<RunEnd> {
        state.over.then(|| RunEnd {
            title: "Over".into(),
            details: vec![],
        })
    }

    fn products() -> &'static [Product] {
        &PRODUCTS
    }
}

type Run = Session<Shell<Shop>>;

fn start() -> Run {
    Session::new((), 7, 1).unwrap()
}

fn press(run: &mut Run, held: u16) {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = held;
    run.step(&inputs);
    run.step(&Inputs::default());
}

fn hear(run: &mut Run, kind: SignalKind, id: u32, value: i64) {
    run.step(&Inputs {
        signal: Some(Signal { kind, id, value }),
        ..Inputs::default()
    });
}

/// The store says it is open and that `owned` (bits) is owned.
fn open_shop(run: &mut Run, owned: i64) {
    hear(run, purchases::STATUS, 0, 0);
    hear(run, purchases::OWNED, 0, owned);
    hear(run, purchases::STATUS, 0, 1);
}

fn idle(run: &mut Run, ticks: u32) {
    for _ in 0..ticks {
        run.step(&Inputs::default());
    }
}

fn store(run: &Run) -> &Purchases {
    &run.state().inner().store
}

#[test]
fn a_run_hears_what_the_store_said_at_the_title_screen() {
    let mut run = start();
    open_shop(&mut run, 1);
    assert_eq!(run.state().phase(), ShellPhase::Title);
    press(&mut run, buttons::START);
    idle(&mut run, 3);
    assert!(store(&run).open() && store(&run).owns(0));
}

#[test]
fn a_new_run_and_a_return_to_the_title_keep_what_is_owned() {
    let mut run = start();
    press(&mut run, buttons::START);
    open_shop(&mut run, 1);
    assert!(store(&run).owns(0));

    press(&mut run, buttons::SECONDARY);
    assert_eq!(run.state().phase(), ShellPhase::Ended);
    let down = {
        let mut inputs = Inputs::default();
        inputs.players[0].axis[1] = -1;
        inputs
    };
    run.step(&down);
    press(&mut run, buttons::START);
    assert_eq!(run.state().phase(), ShellPhase::Playing);
    idle(&mut run, 3);
    assert!(store(&run).open() && store(&run).owns(0), "a new run");

    press(&mut run, buttons::BACK);
    run.step(&down);
    run.step(&Inputs::default());
    run.step(&down);
    press(&mut run, buttons::START);
    assert_eq!(run.state().phase(), ShellPhase::Title);
    assert!(!store(&run).owns(0));
    press(&mut run, buttons::START);
    idle(&mut run, 3);
    assert!(store(&run).open() && store(&run).owns(0), "from the title");
}

#[test]
fn what_arrives_during_a_pause_waits_for_the_run_and_the_state_comes_first() {
    let mut run = start();
    open_shop(&mut run, 0);
    press(&mut run, buttons::START);
    idle(&mut run, 4);
    press(&mut run, buttons::BACK);
    hear(&mut run, purchases::OWNED, 0, 0b11);
    hear(&mut run, purchases::RESULT, 1, Outcome::Purchased.code());
    assert_eq!(run.state().phase(), ShellPhase::Paused);
    assert!(!store(&run).owns(0));
    press(&mut run, buttons::BACK);
    let mut news = 0;
    for _ in 0..5 {
        if store(&run).result().is_some() {
            news += 1;
            assert!(store(&run).ready() && store(&run).owns(0));
        }
        idle(&mut run, 1);
    }
    assert_eq!(news, 1);
    assert_eq!(run.state().inner().results, 1);
}

#[test]
fn a_pause_in_which_nothing_was_said_changes_nothing() {
    let mut run = start();
    open_shop(&mut run, 1);
    press(&mut run, buttons::START);
    idle(&mut run, 4);
    press(&mut run, buttons::BACK);
    press(&mut run, buttons::BACK);
    assert_eq!(run.state().phase(), ShellPhase::Playing);
    for _ in 0..4 {
        assert!(store(&run).open());
        idle(&mut run, 1);
    }
}

#[test]
fn only_the_last_eight_results_wait_through_a_pause() {
    let mut run = start();
    press(&mut run, buttons::START);
    press(&mut run, buttons::BACK);
    for _ in 0..20 {
        hear(&mut run, purchases::RESULT, 0, Outcome::Failed.code());
    }
    press(&mut run, buttons::BACK);
    idle(&mut run, 30);
    assert_eq!(run.state().inner().results, 8);
}

#[test]
fn watching_a_run_again_reaches_the_same_state_and_asks_for_nothing() {
    let mut run = start();
    open_shop(&mut run, 0);
    press(&mut run, buttons::START);
    idle(&mut run, 4);
    let mut buy = Inputs::default();
    buy.players[0].buttons = buttons::ACTION;
    run.step(&buy);
    let kinds = |events: &[Event]| events.iter().map(|e| e.kind).collect::<Vec<_>>();
    assert_eq!(kinds(run.events()), [purchases::BUY, "pressed"]);
    hear(&mut run, purchases::OWNED, 0, 1);
    hear(&mut run, purchases::BUSY, 0, 0);
    hear(&mut run, purchases::RESULT, 1, Outcome::Purchased.code());
    let mut end = Inputs::default();
    end.players[0].buttons = buttons::SECONDARY;
    run.step(&end);
    let (played, results) = (run.state().inner_hash(), run.state().inner().results);
    assert_eq!(results, 1);

    run.step(&Inputs::default());
    let mut confirm = Inputs::default();
    confirm.players[0].buttons = buttons::START;
    run.step(&confirm);
    assert_eq!(run.state().phase(), ShellPhase::Replaying);
    let mut seen = Vec::new();
    while run.state().phase() == ShellPhase::Replaying {
        run.step(&Inputs::default());
        seen.extend(kinds(run.events()));
    }
    assert_eq!(seen, ["pressed"], "the recorded Buy opens no store");
    assert_eq!(run.state().inner_hash(), played);
}

#[test]
fn a_saved_shell_loads_with_what_it_heard() {
    let mut run = start();
    open_shop(&mut run, 1);
    hear(&mut run, purchases::RESULT, 0, Outcome::Restored.code());
    let slot = run.state().save();
    let mut loaded = Shell::<Shop>::load_session(slot, 1).unwrap();
    press(&mut loaded, buttons::START);
    idle(&mut loaded, 5);
    assert!(store(&loaded).owns(0));
    assert_eq!(loaded.state().inner().results, 1);
}

#[test]
fn what_the_shell_holds_is_in_its_hash_and_its_products_are_the_games() {
    let mut told = start();
    hear(&mut told, purchases::OWNED, 0, 1);
    let mut quiet = start();
    idle(&mut quiet, 1);
    assert_ne!(told.hash(), quiet.hash());
    assert_eq!(Shell::<Shop>::products(), &PRODUCTS);
}
