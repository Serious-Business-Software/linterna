//! Heat and power saving read the same on every platform.

use runtime::power::{Heat, NoPower, PowerSource, PowerState, PowerWatch, PretendPower, device};
use std::cell::Cell;
use std::rc::Rc;

const SECOND: u64 = 1_000_000_000;

struct Counted(Rc<Cell<u32>>, Rc<Cell<PowerState>>);

impl PowerSource for Counted {
    fn read(&mut self) -> PowerState {
        self.0.set(self.0.get() + 1);
        self.1.get()
    }
}

#[test]
fn both_phones_scales_become_one() {
    use Heat::{Cool, Critical, Hot, Warm};
    let apple = [-1, 0, 1, 2, 3, 4].map(Heat::from_apple);
    assert_eq!(apple, [Cool, Cool, Warm, Hot, Critical, Cool]);
    let android = [-1, 0, 1, 2, 3, 4, 5, 6].map(Heat::from_android);
    assert_eq!(
        android,
        [
            Cool, Cool, Warm, Hot, Critical, Critical, Critical, Critical
        ]
    );
    assert!(Cool < Warm && Warm < Hot && Hot < Critical);
    for heat in [Cool, Warm, Hot, Critical] {
        assert_eq!(Heat::named(heat.name()), Some(heat));
    }
    assert_eq!(Heat::named("tepid"), None);
}

#[test]
fn a_desktop_is_cool_and_a_pretended_state_wins() {
    assert_eq!(NoPower.read(), PowerState::default());
    assert_eq!(device().read(), PowerState::default());
    let env = |heat: Option<&'static str>, low: Option<&'static str>| {
        PretendPower::from_env(move |key| {
            let value = if key == "LINTERNA_HEAT" { heat } else { low };
            value.map(String::from)
        })
        .map(|mut p| p.read())
    };
    assert_eq!(env(None, None), None);
    assert_eq!(env(Some("tepid"), Some("0")), None);
    let hot = PowerState {
        heat: Heat::Hot,
        saving: false,
    };
    assert_eq!(env(Some("hot"), None), Some(hot));
    let saving = PowerState {
        heat: Heat::Cool,
        saving: true,
    };
    assert_eq!(env(None, Some("1")), Some(saving));
}

#[test]
fn the_device_is_asked_once_a_second() {
    let (asked, state) = (Rc::new(Cell::new(0)), Rc::new(Cell::default()));
    let mut watch = PowerWatch::new(Box::new(Counted(asked.clone(), state.clone())));
    assert_eq!(asked.get(), 1);
    let hot = PowerState {
        heat: Heat::Hot,
        saving: true,
    };
    state.set(hot);
    for _ in 0..9 {
        assert_eq!(watch.advance(SECOND / 10), PowerState::default());
    }
    assert_eq!(asked.get(), 1);
    assert_eq!(watch.advance(SECOND / 10), hot);
    assert_eq!((asked.get(), watch.state()), (2, hot));
    // A long pause asks once, not once for every second of it.
    watch.advance(60 * SECOND);
    assert_eq!(asked.get(), 3);
}
