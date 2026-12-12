//! The rest of the conformance suite: reused versions are reported, racing uploads have one winner, declared limits
//! hold with tombstones outside the slot limit, and games are kept apart.

use cloud_saves::conformance::check;
use cloud_saves::{
    Capabilities, CloudBackend, CloudError, Expect, MemoryBackend, RemoteSlot, SlotMeta, Version,
};

fn pair(backend: MemoryBackend) -> (MemoryBackend, MemoryBackend) {
    (backend.clone(), backend)
}

#[test]
fn undeclared_limits_and_skipped_races_are_noted() {
    let notes = check(|_| pair(MemoryBackend::new()), |_| {}).unwrap();
    assert_eq!(
        notes,
        [
            "limits: no size limit declared",
            "limits: no slot limit declared"
        ]
    );
    let notes = check(
        |_| pair(MemoryBackend::new().without_conditional_writes()),
        |_| {},
    )
    .unwrap();
    assert!(notes.contains(&"racing uploads: skipped, no conditional writes".to_string()));
}

#[test]
fn declared_limits_are_checked() {
    let notes = check(
        |_| pair(MemoryBackend::new().with_limits(Some(4096), Some(3))),
        |_| {},
    )
    .unwrap();
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn the_other_game_is_cleaned_up_too() {
    let mut cleaned = Vec::new();
    check(
        |_| pair(MemoryBackend::new()),
        |game| cleaned.push(game.to_owned()),
    )
    .unwrap();
    assert!(cleaned.iter().any(|g| g.ends_with("-other")));
}

/// A wrapper that changes one behaviour of the memory backend.
struct Odd {
    inner: MemoryBackend,
    same_version: bool,
    tombstones_count: bool,
}

impl CloudBackend for Odd {
    fn id(&self) -> String {
        self.inner.id()
    }
    fn capabilities(&self) -> Capabilities {
        self.inner.capabilities()
    }
    fn list(&mut self, game: &str) -> Result<Vec<RemoteSlot>, CloudError> {
        self.inner
            .list(game)
            .map(|l| l.into_iter().map(|r| self.relabel(r)).collect())
    }
    fn download(
        &mut self,
        game: &str,
        slot: &str,
    ) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError> {
        let found = self.inner.download(game, slot)?;
        Ok(found.map(|(r, b)| (self.relabel(r), b)))
    }
    fn upload(
        &mut self,
        game: &str,
        slot: &str,
        bytes: &[u8],
        meta: &SlotMeta,
        expect: &Expect,
    ) -> Result<RemoteSlot, CloudError> {
        let max = self.inner.capabilities().max_slots;
        if self.tombstones_count
            && let Some(max) = max
            && self.inner.download(game, slot)?.is_none()
            && self.inner.list(game)?.len() >= max as usize
        {
            return Err(CloudError::SlotLimit);
        }
        let expect = match expect {
            Expect::Version(v) if self.same_version => self.real(game, slot, v),
            other => other.clone(),
        };
        let result = self.inner.upload(game, slot, bytes, meta, &expect);
        result
            .map(|r| self.relabel(r))
            .map_err(|e| self.relabel_conflict(e))
    }
    fn remove(&mut self, game: &str, slot: &str, expect: &Version) -> Result<(), CloudError> {
        let real = match self.real(game, slot, expect) {
            Expect::Version(v) => v,
            Expect::Absent => expect.clone(),
        };
        let result = self.inner.remove(game, slot, &real);
        result.map_err(|e| self.relabel_conflict(e))
    }
}

impl Odd {
    /// Every slot of a version-reusing backend reports one version per tick.
    fn relabel(&self, mut r: RemoteSlot) -> RemoteSlot {
        if self.same_version {
            r.version = Version(format!("v{}", r.meta.tick));
        }
        r
    }

    fn relabel_conflict(&self, e: CloudError) -> CloudError {
        match e {
            CloudError::Conflict { current } => CloudError::Conflict {
                current: current.map(|r| self.relabel(r)),
            },
            other => other,
        }
    }

    fn real(&mut self, game: &str, slot: &str, v: &Version) -> Expect {
        match self.inner.download(game, slot) {
            Ok(Some((r, _))) if self.relabel(r.clone()).version == *v => Expect::Version(r.version),
            _ => Expect::Version(v.clone()),
        }
    }
}

fn odd(same_version: bool, tombstones_count: bool) -> impl FnMut(&str) -> (Odd, Odd) {
    move |_| {
        let store = MemoryBackend::new().with_limits(None, Some(3));
        let make = |inner| Odd {
            inner,
            same_version,
            tombstones_count,
        };
        (make(store.clone()), make(store))
    }
}

#[test]
fn a_reused_version_is_reported_not_failed() {
    let notes = check(odd(true, false), |_| {}).unwrap();
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("versions are not reused: reported")),
        "{notes:?}"
    );
}

#[test]
fn counting_tombstones_toward_the_slot_limit_fails() {
    let failed = check(odd(false, true), |_| {}).unwrap_err();
    assert!(failed.starts_with("limits: uploading over"), "{failed}");
}
