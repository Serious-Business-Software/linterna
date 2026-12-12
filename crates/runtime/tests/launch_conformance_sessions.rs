//! Conformance session checks (2 to 4 and 9 to 12) on an in-memory backing, one at a time, so a failure names the
//! check. The whole suite runs on `SlotProfile` in `launch_conformance_slots.rs`; this file fails on the parent
//! because the checks are missing.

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
fn check_2_an_end_saves_then_cycles() {
    conformance::check_2_an_end_saves_then_cycles(&mut Shared::default());
}

#[test]
fn check_3_a_date_change_waits_for_rest() {
    conformance::check_3_a_date_change_waits_for_rest(&mut Shared::default());
}

#[test]
fn check_4_long_backgrounds_restart_at_rest() {
    conformance::check_4_long_backgrounds_restart_at_rest(&mut Shared::default());
}

#[test]
fn check_9_playback_never_writes() {
    conformance::check_9_playback_never_writes(&mut Shared::default());
}

#[test]
fn check_10_config_replacement_relaunches() {
    conformance::check_10_config_replacement_relaunches(&mut Shared::default());
}

#[test]
fn check_11_without_a_driver_nothing_changes() {
    conformance::check_11_without_a_driver_nothing_changes(&mut Shared::default());
}

#[test]
fn check_12_begin_tick_and_background_calls() {
    conformance::check_12_begin_tick_and_background_calls(&mut Shared::default());
}

#[test]
fn the_whole_suite_passes_on_memory_too() {
    conformance::all(&mut Shared::default());
}
