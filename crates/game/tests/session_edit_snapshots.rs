mod toy;

use game::session::Session;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use toy::{Toy, ToyConfig};

fn session() -> Session<Toy> {
    Session::new(ToyConfig { start: 1 }, 9, 1).unwrap()
}

#[test]
fn seeking_through_automatic_snapshot_thinning_keeps_an_edit() {
    let mut run = session();
    let initial = run.hash();
    run.step(&Inputs::default());
    run.with_state(|s| s.counter = 2_000_000);
    let edited = run.hash();
    let next = run.step(&Inputs::default());

    for _ in 0..512 {
        run.step(&Inputs::default());
    }
    assert!(run.snapshot_count() <= 65);
    assert_eq!(run.seek(0).unwrap(), initial);
    assert_eq!(run.seek(1).unwrap(), edited);
    assert_eq!(run.seek(2).unwrap(), next);
    assert_eq!(run.edited_at(), Some(1));
}

#[test]
fn explicit_edits_survive_count_pressure_and_leave_with_the_discarded_future() {
    let mut run = session();
    let mut hashes = Vec::new();
    for tick in 1..=80 {
        run.step(&Inputs::default());
        run.with_state(|s| s.counter = 100_000 * tick);
        hashes.push(run.hash());
    }
    for _ in 0..128 {
        run.step(&Inputs::default());
    }

    let mut fork = run.clone();
    for (index, hash) in hashes.into_iter().enumerate().rev() {
        assert_eq!(fork.seek(index as u32 + 1).unwrap(), hash, "edit {index}");
    }

    fork.step(&Inputs::default());
    assert_eq!(fork.tick_index(), 2);
    assert_eq!(fork.edited_at(), Some(1));
    assert!(fork.seek(3).is_err(), "the edit in the old future is gone");
    assert!(fork.snapshot_count() <= 3);
    assert!(run.seek(80).is_ok(), "the original still has its history");
}

/// Carries a synthetic byte estimate so the tests can exercise budget pressure without allocating it.
struct WeightedState;

impl Game for WeightedState {
    type Config = ();
    type State = u64;
    const NAME: &'static str = "weighted_state";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<u64, ConfigError> {
        Ok(0)
    }

    fn tick(weight: &mut u64, inputs: &Inputs, _: &mut TickCtx) {
        *weight = if inputs.players[0].buttons & game::buttons::ACTION != 0 {
            1 << 20
        } else {
            128 << 20
        };
    }

    fn hash(weight: &u64, hash: &mut StateHasher) {
        hash.write_u32(*weight as u32);
        hash.write_u32((*weight >> 32) as u32);
    }

    fn snapshot_bytes(weight: &u64, previous: &u64) -> u64 {
        if weight == previous { 0 } else { *weight }
    }
}

#[test]
fn an_edited_anchor_allows_byte_thinning_to_drop_the_only_automatic_snapshot() {
    let mut run = Session::<WeightedState>::new((), 9, 1).unwrap();
    run.with_state(|weight| *weight = 5);
    let edit = run.hash();
    let next = run.step(&Inputs::default());

    assert_eq!(run.snapshot_count(), 1);
    assert_eq!(run.snapshot_bytes(), 0);
    assert_eq!(run.seek(0).unwrap(), edit);
    assert_eq!(run.seek(1).unwrap(), next);
}

#[test]
fn byte_thinning_keeps_its_chronological_order_when_it_can_drop_an_automatic_snapshot() {
    let mut run = Session::<WeightedState>::new((), 9, 1).unwrap();
    let mut cheap = Inputs::default();
    cheap.players[0].buttons = game::buttons::ACTION;
    run.step(&cheap);
    run.with_state(|weight| *weight = 0);
    let edit = run.hash();
    run.step(&cheap);
    let heavy = run.step(&Inputs::default());

    assert_eq!(run.snapshot_count(), 3);
    assert_eq!(run.snapshot_bytes(), 1 << 20);
    assert_eq!(run.seek(1).unwrap(), edit);
    assert_eq!(run.seek(3).unwrap(), heavy);
}

#[test]
fn byte_thinning_can_drop_an_automatic_snapshot_when_edits_fill_the_other_slots() {
    let mut run = Session::<WeightedState>::new((), 9, 1).unwrap();
    let mut cheap = Inputs::default();
    cheap.players[0].buttons = game::buttons::ACTION;
    run.step(&cheap);
    run.with_state(|weight| *weight = 0);
    let edit = run.hash();
    let heavy = run.step(&Inputs::default());

    assert_eq!(run.snapshot_count(), 2);
    assert_eq!(run.snapshot_bytes(), 0);
    assert_eq!(run.seek(1).unwrap(), edit);
    assert_eq!(run.seek(2).unwrap(), heavy);
}

#[test]
fn branching_before_an_edit_recovers_the_unsaturated_byte_total() {
    let mut run = Session::<WeightedState>::new((), 9, u32::MAX).unwrap();
    for bytes in [7, 11, u64::MAX] {
        run.step(&Inputs::default());
        run.with_state(|weight| *weight = bytes);
    }
    assert_eq!(run.snapshot_bytes(), u64::MAX);

    run.seek(2).unwrap();
    assert_eq!(*run.state(), 11);
    run.step(&Inputs::default());
    assert_eq!(run.snapshot_bytes(), 18);
}
