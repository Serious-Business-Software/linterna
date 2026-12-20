//! OP-5a: `OnlineMatch` in the room: the code to share, refusals and the host leaving before the start.

use game::{Game, Netplay};
use netplay::lobby::MemoryRelay;
use netplay::online::{OnlineMatch, OnlineOptions, OnlinePhase};
use netplay::start::DelayPolicy;
use pong::{Pong, PongConfig};

const FRAME_NS: u64 = 16_666_667;

fn options(name: &str) -> OnlineOptions {
    OnlineOptions {
        name: name.into(),
        config: serde_json::to_value(PongConfig::default()).unwrap(),
        seed: 5,
        delay: DelayPolicy::Fixed(2),
        random: Box::new(|| 7),
    }
}

fn code_of<G: Game>(m: &OnlineMatch<G>) -> Option<String> {
    match m.phase() {
        OnlinePhase::Waiting { code } => Some(code.clone()),
        _ => None,
    }
}

fn frame(relay: &MemoryRelay, now: u64, m: &mut OnlineMatch<Pong>) {
    relay.set_now(now);
    m.frame(now, FRAME_NS, &mut |_: &_| Vec::new());
}

#[test]
fn a_wrong_code_ends_in_no_such_room() {
    let mut relay = MemoryRelay::new(4);
    let mut lost = OnlineMatch::<Pong>::join(&mut relay, "ABCDEF", options("Ada")).unwrap();
    frame(&relay, 1, &mut lost);
    assert_eq!(*lost.phase(), OnlinePhase::Ended("no_such_room".into()));
}

#[test]
fn a_game_that_does_not_play_online_is_refused() {
    struct Solo;
    impl Game for Solo {
        type Config = PongConfig;
        type State = <Pong as Game>::State;
        const NAME: &'static str = "solo";
        const TICK_RATE: u32 = 60;
        fn init(c: &PongConfig, seed: u32) -> Result<Self::State, game::ConfigError> {
            Pong::init(c, seed)
        }
        fn tick(s: &mut Self::State, i: &game::Inputs, ctx: &mut game::TickCtx) {
            Pong::tick(s, i, ctx);
        }
        fn hash(s: &Self::State, h: &mut game::StateHasher) {
            Pong::hash(s, h);
        }
        fn draw(s: &Self::State, out: &mut game::DrawList) {
            Pong::draw(s, out);
        }
        fn view(s: &Self::State) -> game::View {
            Pong::view(s)
        }
    }
    assert_eq!(Solo::NETPLAY, Netplay::OFF);
    let mut relay = MemoryRelay::new(5);
    let err = OnlineMatch::<Solo>::host(&mut relay, options("Ada"))
        .err()
        .expect("refused");
    assert!(err.contains("does not play online"), "{err}");
    assert_eq!(relay.room_count(), 0);
}

#[test]
fn the_host_leaving_before_the_start_ends_the_joiner() {
    let mut relay = MemoryRelay::new(6);
    let mut host = OnlineMatch::<Pong>::host(&mut relay, options("Ada")).unwrap();
    frame(&relay, 1, &mut host);
    frame(&relay, 2, &mut host);
    let code = code_of(&host).expect("waiting");
    let mut guest = OnlineMatch::<Pong>::join(&mut relay, &code, options("Grace")).unwrap();
    frame(&relay, 3, &mut guest);
    frame(&relay, 4, &mut guest);
    assert_eq!(code_of(&guest), Some(code));
    host.leave();
    frame(&relay, 5, &mut guest);
    match guest.phase() {
        OnlinePhase::Ended(reason) => assert!(reason.contains("host left"), "{reason}"),
        other => panic!("expected the joiner to end, got {other:?}"),
    }
}
