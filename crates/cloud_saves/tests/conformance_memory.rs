//! The conformance suite passes on the memory backend, reports what it skipped without conditional writes, cleans
//! up after every case, and catches a backend that claims conditional writes but ignores them.

use cloud_saves::conformance::check;
use cloud_saves::{
    Capabilities, CloudBackend, CloudError, Expect, MemoryBackend, RemoteSlot, SlotMeta, Version,
};

fn pair(backend: MemoryBackend) -> (MemoryBackend, MemoryBackend) {
    (backend.clone(), backend)
}

#[test]
fn the_memory_backend_conforms() {
    let notes = check(|_| pair(MemoryBackend::new()), |_| {}).unwrap();
    assert!(notes.iter().all(|n| !n.contains("skipped")), "{notes:?}");
}

#[test]
fn without_conditional_writes_the_conditional_cases_are_skipped() {
    let notes = check(
        |_| pair(MemoryBackend::new().without_conditional_writes()),
        |_| {},
    )
    .unwrap();
    assert!(notes.contains(&"conditional uploads: skipped, no conditional writes".to_string()));
}

#[test]
fn every_game_made_is_cleaned_up() {
    let (mut made, mut cleaned) = (Vec::new(), Vec::new());
    check(
        |game| {
            made.push(game.to_owned());
            pair(MemoryBackend::new())
        },
        |game| cleaned.push(game.to_owned()),
    )
    .unwrap();
    assert!(made.len() >= 5);
    assert!(
        made.iter()
            .all(|g| g.starts_with("conformance-") && cleaned.contains(g))
    );
    let mut unique = made.clone();
    unique.dedup();
    assert_eq!(unique, made);
}

/// Claims conditional writes but ignores them.
struct Careless(MemoryBackend);

impl CloudBackend for Careless {
    fn id(&self) -> String {
        self.0.id()
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            conditional_writes: true,
            ..self.0.capabilities()
        }
    }
    fn list(&mut self, game: &str) -> Result<Vec<RemoteSlot>, CloudError> {
        self.0.list(game)
    }
    fn download(
        &mut self,
        game: &str,
        slot: &str,
    ) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError> {
        self.0.download(game, slot)
    }
    fn upload(
        &mut self,
        game: &str,
        slot: &str,
        bytes: &[u8],
        meta: &SlotMeta,
        expect: &Expect,
    ) -> Result<RemoteSlot, CloudError> {
        self.0.upload(game, slot, bytes, meta, expect)
    }
    fn remove(&mut self, game: &str, slot: &str, expect: &Version) -> Result<(), CloudError> {
        self.0.remove(game, slot, expect)
    }
}

#[test]
fn a_backend_that_ignores_conditions_fails() {
    let failed = check(
        |_| {
            let store = MemoryBackend::new().without_conditional_writes();
            (Careless(store.clone()), Careless(store))
        },
        |_| {},
    )
    .unwrap_err();
    assert!(failed.starts_with("conditional uploads:"), "{failed}");
}
