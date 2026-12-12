//! A profile the game refuses at start (E4 review fix): conformance check 13 on an in-memory backing, and a
//! config replacement that clears a pending restart.

use runtime::launch::MemoryProfile;
use runtime::launch::ProfileStore;
use runtime::launch::conformance::{self, ConformanceHost, Fault};
use std::cell::RefCell;
use std::rc::Rc;

/// One shared `MemoryProfile`, behind a store handle per `open`.
#[derive(Default)]
struct Shared(Rc<RefCell<MemoryProfile>>);

struct Handle(Rc<RefCell<MemoryProfile>>);

impl ProfileStore for Handle {
    fn load(&self) -> Result<Option<Result<String, String>>, String> {
        self.0.borrow().load()
    }

    fn save(&mut self, text: &str) -> Result<(), String> {
        self.0.borrow_mut().save(text)
    }

    fn set_aside(&mut self) -> Result<(), String> {
        self.0.borrow_mut().set_aside()
    }
}

impl ConformanceHost for Shared {
    type Store = Handle;

    fn open(&mut self, _: &str) -> Handle {
        Handle(Rc::clone(&self.0))
    }

    fn reset(&mut self) {
        *self.0.borrow_mut() = MemoryProfile::default();
    }

    fn raw(&self, _: &str) -> Option<Vec<u8>> {
        self.0.borrow().text.clone()
    }

    fn put_raw(&mut self, _: &str, bytes: &[u8]) {
        self.0.borrow_mut().text = Some(bytes.to_vec());
    }

    fn asides(&self, _: &str) -> Vec<Vec<u8>> {
        self.0.borrow().aside.clone()
    }

    fn fault(&mut self, fault: Fault) {
        let mut store = self.0.borrow_mut();
        store.fail_load = fault == Fault::FailLoad;
        store.fail_save = fault == Fault::FailSave;
        store.fail_aside = fault == Fault::FailAside;
    }
}

#[test]
fn check_13_a_profile_the_game_refuses_is_set_aside() {
    conformance::check_13_a_profile_the_game_refuses_is_set_aside(&mut Shared::default());
}

#[test]
fn the_whole_suite_still_passes() {
    conformance::all(&mut Shared::default());
}

#[test]
fn a_config_replacement_clears_a_restart_that_was_due() {
    let mut host = Shared::default();
    let (mut live, _) = conformance::launch(&mut host, runtime::launch::SeedPolicy::Fixed(1));
    live.backgrounded();
    live.driver_mut().unwrap().clock_mut().wall += 1_000;
    live.foregrounded(0);
    live.replace_config(serde_json::json!(0)).unwrap();
    assert!(live.take_cycled());
    for _ in 0..30 {
        conformance::press(&mut live, 0);
    }
    assert!(
        !live.take_cycled(),
        "the long background already ended in the replacement"
    );
}
