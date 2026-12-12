//! Conformance checks 6 to 8 on the desktop and iOS store, one at a time, so a failure names the check. The whole
//! suite runs in `launch_conformance_slots.rs`; this file fails on the parent because the checks are missing.

use runtime::launch::conformance::{self, ConformanceHost, Fault};
use runtime::launch::{SlotProfile, profile_slot};
use runtime::saves::SaveSlots;
use std::path::PathBuf;

/// A save folder whose faults are injected through the file system, as in `launch_conformance_slots.rs`.
struct Folder {
    root: PathBuf,
}

impl Folder {
    fn new(check: &str) -> Folder {
        let name = format!("linterna-failures-{check}-{}", std::process::id());
        Folder {
            root: std::env::temp_dir().join(name),
        }
    }

    fn saves(&self) -> PathBuf {
        self.root.join("saves")
    }

    fn file(&self, game: &str) -> PathBuf {
        self.saves().join(format!("{}.json", profile_slot(game)))
    }

    fn held(&self) -> PathBuf {
        self.root.join("held")
    }

    #[allow(clippy::permissions_set_readonly_false)]
    fn writable(&self, on: bool) {
        if let Ok(meta) = std::fs::metadata(self.saves()) {
            let mut permissions = meta.permissions();
            permissions.set_readonly(!on);
            std::fs::set_permissions(self.saves(), permissions).unwrap();
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        self.writable(true);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl ConformanceHost for Folder {
    type Store = SlotProfile;

    fn open(&mut self, game: &str) -> SlotProfile {
        SlotProfile::new(SaveSlots::in_dir(self.saves()), game)
    }

    fn reset(&mut self) {
        self.writable(true);
        let _ = std::fs::remove_dir_all(&self.root);
        std::fs::create_dir_all(self.saves()).unwrap();
    }

    fn raw(&self, game: &str) -> Option<Vec<u8>> {
        std::fs::read(self.file(game)).ok()
    }

    fn put_raw(&mut self, game: &str, bytes: &[u8]) {
        std::fs::write(self.file(game), bytes).unwrap();
    }

    fn asides(&self, _: &str) -> Vec<Vec<u8>> {
        Vec::new()
    }

    fn fault(&mut self, fault: Fault) {
        let slot = self.file(conformance::Counter::NAME_FOR_HOSTS);
        match fault {
            Fault::None => {
                self.writable(true);
                if slot.is_dir() {
                    std::fs::remove_dir(&slot).unwrap();
                }
                if self.held().exists() {
                    std::fs::rename(self.held(), &slot).unwrap();
                }
            }
            Fault::FailLoad => {
                if slot.exists() {
                    std::fs::rename(&slot, self.held()).unwrap();
                }
                std::fs::create_dir(&slot).unwrap();
            }
            Fault::FailSave | Fault::FailAside => self.writable(false),
        }
    }
}

#[test]
fn check_6_failed_loads_and_set_asides_never_write() {
    conformance::check_6_failed_loads_and_set_asides_never_write(&mut Folder::new("6"));
}

#[test]
fn check_7_failed_writes_are_retried() {
    conformance::check_7_failed_writes_are_retried(&mut Folder::new("7"));
}

#[test]
fn check_8_null_and_oversized_profiles() {
    conformance::check_8_null_and_oversized_profiles(&mut Folder::new("8"));
}
