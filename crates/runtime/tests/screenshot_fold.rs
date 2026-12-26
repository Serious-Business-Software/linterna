//! Resize and fold contract: a capture draws as a folding phone does, so a game's fold layout is seen without one.

use game::progress::DrawCtx;
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, WindowView};
use runtime::screenshot::Screenshots;
use std::cell::RefCell;

thread_local! {
    static SEEN: RefCell<Vec<WindowView>> = const { RefCell::new(Vec::new()) };
}

struct Folds;

impl Game for Folds {
    type Config = ();
    type State = ();
    const NAME: &'static str = "folds";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw_with(_: &(), ctx: &DrawCtx<'_>, _: &mut DrawList) {
        SEEN.with_borrow_mut(|seen| seen.push(ctx.window_view::<Folds>()));
    }
}

#[test]
fn a_capture_has_the_devices_window_and_fold() {
    let session = Session::<Folds>::new((), 1, 60).unwrap();
    let mut shots = Screenshots::new().expect("the software adapter");
    let size = [951, 669];
    let capture = |shots: &mut Screenshots| {
        SEEN.with_borrow_mut(Vec::clear);
        shots.image(&session, size).unwrap();
        SEEN.with_borrow(|seen| *seen.last().unwrap())
    };
    let plain = capture(&mut shots);
    assert_eq!((plain.safe, plain.fold), (plain.shown, None));

    shots.set_device([0, 0, 84, 0], true);
    shots.set_fold(Some(([455, 0, 496, 669], true)));
    let bent = capture(&mut shots);
    assert!(bent.safe.right < bent.shown.right);
    let fold = bent.fold.expect("the strip crosses the window");
    assert!(fold.bent && fold.is_upright());

    shots.set_fold(None);
    assert_eq!(capture(&mut shots).fold, None);
}
