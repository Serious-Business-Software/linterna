//! The launch conformance suite on the desktop and iOS store: `SlotProfile` in a save folder.

use runtime::launch::conformance::{self, ConformanceHost, Fault};
use runtime::launch::{SlotProfile, profile_slot};
use runtime::saves::SaveSlots;
use std::path::PathBuf;

struct SlotHost {
    root: PathBuf,
}

impl SlotHost {
    fn new() -> SlotHost {
        let root = std::env::temp_dir().join(format!("linterna-slot-host-{}", std::process::id()));
        SlotHost { root }
    }

    fn saves(&self) -> PathBuf {
        self.root.join("saves")
    }

    fn file(&self, slot: &str) -> PathBuf {
        self.saves().join(format!("{slot}.json"))
    }

    fn held(&self, game: &str) -> PathBuf {
        self.root.join(format!("{}.held", profile_slot(game)))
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

impl Drop for SlotHost {
    fn drop(&mut self) {
        self.writable(true);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl ConformanceHost for SlotHost {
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
        std::fs::read(self.file(&profile_slot(game))).ok()
    }

    fn put_raw(&mut self, game: &str, bytes: &[u8]) {
        std::fs::write(self.file(&profile_slot(game)), bytes).unwrap();
    }

    fn asides(&self, game: &str) -> Vec<Vec<u8>> {
        let first = format!("{}-unreadable", profile_slot(game));
        let mut found = Vec::new();
        for n in 1.. {
            let name = if n == 1 {
                first.clone()
            } else {
                format!("{first}-{n}")
            };
            match std::fs::read(self.file(&name)) {
                Ok(bytes) => found.push(bytes),
                Err(_) => break,
            }
        }
        found
    }

    fn fault(&mut self, fault: Fault) {
        let game = conformance::Counter::NAME_FOR_HOSTS;
        let slot = self.file(&profile_slot(game));
        match fault {
            Fault::None => {
                self.writable(true);
                if slot.is_dir() {
                    std::fs::remove_dir(&slot).unwrap();
                }
                if self.held(game).exists() {
                    std::fs::rename(self.held(game), &slot).unwrap();
                }
            }
            Fault::FailLoad => {
                if slot.exists() {
                    std::fs::rename(&slot, self.held(game)).unwrap();
                }
                std::fs::create_dir(&slot).unwrap();
            }
            Fault::FailSave | Fault::FailAside => self.writable(false),
        }
    }
}

#[test]
fn slot_profiles_pass_the_launch_conformance_suite() {
    conformance::all(&mut SlotHost::new());
}
