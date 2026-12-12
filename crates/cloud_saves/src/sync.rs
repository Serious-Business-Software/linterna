//! Sync: brings one game's local slots and a backend into step, slot by slot, deciding by content hash.
//!
//! For each slot, with L the local content, R the cloud's and B what both held when last in step (the record):
//! L = R is recorded and nothing moves (this also heals a crash between a transfer and the record write). If only
//! one side changed since B, the change goes to the other side: an upload names the version it replaces, and a
//! download replaces the local slot only if it still holds what sync read. A delete travels as a tombstone, and
//! only a sound tombstone deletes a local save: a slot missing from the cloud is uploaded again, never taken as a
//! delete. If both changed, a change beats a delete; two changes are a conflict. The store is locked only for each
//! local read and each compare and replace, never across a backend call.

use crate::content::{save_meta, tombstone, verify};
use crate::record::{SyncRecord, Synced};
use crate::{CloudBackend, CloudError, Content, Expect, RemoteSlot};
use game::save::{SaveStore, SharedStore, valid_slot};
use std::collections::BTreeSet;

/// What one sync did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub uploaded: Vec<String>,
    pub downloaded: Vec<String>,
    /// Deleted here because they were deleted elsewhere.
    pub deleted_here: Vec<String>,
    /// Deleted in the cloud because they were deleted here.
    pub deleted_there: Vec<String>,
    /// Changed on both sides; both are left as they are.
    pub conflicts: Vec<String>,
    /// The cloud's copy failed its checks, so the local slot stays; with why.
    pub damaged: Vec<(String, String)>,
    /// Failed for another reason (such as a damaged local save, which is never uploaded); with why.
    pub failed: Vec<(String, String)>,
    /// What stopped the run early, such as `Unavailable`; everything done before it is kept.
    pub stopped: Option<CloudError>,
}

/// Another sync of the same store is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a sync is already running")]
pub struct SyncBusy;

/// Syncs `game`'s slots in `store` with `backend`, waiting for a sync of the same store already running.
/// `now_ms` dates the tombstones of slots deleted here.
pub fn sync<S: SaveStore>(
    game: &str,
    store: &SharedStore<S>,
    backend: &mut (impl CloudBackend + ?Sized),
    now_ms: u64,
) -> SyncReport {
    let _one = store.sync_lock();
    run(game, store, backend, now_ms)
}

/// Like [`sync`], but returns at once while another sync of the same store runs.
pub fn try_sync<S: SaveStore>(
    game: &str,
    store: &SharedStore<S>,
    backend: &mut (impl CloudBackend + ?Sized),
    now_ms: u64,
) -> Result<SyncReport, SyncBusy> {
    let _one = store.try_sync_lock().ok_or(SyncBusy)?;
    Ok(run(game, store, backend, now_ms))
}

struct Run<'a, S, B: ?Sized> {
    game: &'a str,
    id: String,
    store: &'a SharedStore<S>,
    backend: &'a mut B,
    record: SyncRecord,
    now_ms: u64,
    report: SyncReport,
}

/// The slot is done, or must be decided again against what the cloud holds now.
enum Step {
    Done,
    Again(Option<RemoteSlot>),
}

fn run<S: SaveStore>(
    game: &str,
    store: &SharedStore<S>,
    backend: &mut (impl CloudBackend + ?Sized),
    now_ms: u64,
) -> SyncReport {
    let report = SyncReport::default();
    let local = store.with(|s| Ok((SyncRecord::load(s)?, s.slots()?)));
    let (record, local) = match local {
        Ok(found) => found,
        Err(why) => return stop(report, CloudError::Other(why)),
    };
    let remote = match backend.list(game) {
        Ok(remote) => remote,
        Err(e) => return stop(report, e),
    };
    let id = backend.id();
    let mut slots: BTreeSet<String> = local.into_iter().chain(record.slots(&id)).collect();
    slots.extend(remote.iter().map(|r| r.slot.clone()));
    slots.retain(|slot| valid_slot(slot));
    let mut run = Run {
        game,
        id,
        store,
        backend,
        record,
        now_ms,
        report,
    };
    for slot in slots {
        let mut theirs = remote.iter().find(|r| r.slot == slot).cloned();
        for _ in 0..3 {
            match run.step(&slot, theirs.take()) {
                Ok(Step::Done) => break,
                Ok(Step::Again(now)) => theirs = now,
                Err(e @ (CloudError::Unavailable(_) | CloudError::Unauthorized)) => {
                    return stop(run.report, e);
                }
                Err(e) => {
                    run.report.failed.push((slot.clone(), e.to_string()));
                    break;
                }
            }
        }
    }
    run.report
}

fn stop(mut report: SyncReport, e: CloudError) -> SyncReport {
    report.stopped = Some(e);
    report
}

impl<S: SaveStore, B: CloudBackend + ?Sized> Run<'_, S, B> {
    fn step(&mut self, slot: &str, theirs: Option<RemoteSlot>) -> Result<Step, CloudError> {
        let text = self
            .store
            .with(|s| s.read(slot))
            .map_err(CloudError::Other)?;
        let l = match &text {
            Some(text) => match save_meta(self.game, text) {
                Ok(meta) => Some(meta.content_hash),
                Err(why) => {
                    let why = format!("the save here is damaged and stays here: {why}");
                    self.report.failed.push((slot.to_owned(), why));
                    return Ok(Step::Done);
                }
            },
            None => None,
        };
        let r = theirs
            .as_ref()
            .filter(|r| !r.meta.tombstone)
            .map(|r| r.meta.content_hash.clone());
        let b = self.record.get(&self.id, slot).map(|s| s.hash.clone());
        if l == r {
            if theirs.is_some() || b.is_some() {
                let version = theirs.map(|r| r.version);
                self.remember(slot, Synced { version, hash: l })?;
            }
            return Ok(Step::Done);
        }
        let (local_changed, remote_changed) = (b.as_ref() != Some(&l), b.as_ref() != Some(&r));
        match (theirs, local_changed, remote_changed) {
            (Some(theirs), false, true) => self.pull(slot, &text, theirs),
            (theirs, false, _) | (theirs, true, false) => self.push(slot, &text, l, theirs),
            (Some(theirs), true, true) if l.is_none() => self.pull(slot, &text, theirs),
            (theirs, true, true) if r.is_none() => self.push(slot, &text, l, theirs),
            _ => {
                self.report.conflicts.push(slot.to_owned());
                Ok(Step::Done)
            }
        }
    }

    /// Takes the cloud's slot, checked, if the local slot still holds `text`.
    fn pull(
        &mut self,
        slot: &str,
        text: &Option<String>,
        theirs: RemoteSlot,
    ) -> Result<Step, CloudError> {
        let Some((fresh, bytes)) = self.backend.download(self.game, slot)? else {
            return Ok(Step::Again(None));
        };
        if fresh.meta.content_hash != theirs.meta.content_hash
            || fresh.meta.tombstone != theirs.meta.tombstone
        {
            return Ok(Step::Again(Some(fresh)));
        }
        let content = match verify(self.game, &fresh, &bytes) {
            Ok(content) => content,
            Err(why) => {
                self.report.damaged.push((slot.to_owned(), why));
                return Ok(Step::Done);
            }
        };
        let new = String::from_utf8(bytes).map_err(|e| CloudError::Other(e.to_string()))?;
        let replaced = self.store.with(|s| {
            if s.read(slot)? != *text {
                return Ok(false);
            }
            match content {
                Content::Save(_) => s.write(slot, &new)?,
                Content::Deleted => {
                    s.remove(slot)?;
                }
            }
            Ok(true)
        });
        if !replaced.map_err(CloudError::Other)? {
            return Ok(Step::Again(Some(fresh)));
        }
        let (hash, done) = match content {
            Content::Save(hash) => (Some(hash), &mut self.report.downloaded),
            Content::Deleted => (None, &mut self.report.deleted_here),
        };
        done.push(slot.to_owned());
        self.remember(
            slot,
            Synced {
                version: Some(fresh.version),
                hash,
            },
        )
    }

    /// Uploads the local slot (a tombstone if it was deleted here) in place of `theirs`.
    fn push(
        &mut self,
        slot: &str,
        text: &Option<String>,
        l: Option<String>,
        theirs: Option<RemoteSlot>,
    ) -> Result<Step, CloudError> {
        let expect = theirs.map_or(Expect::Absent, |r| Expect::Version(r.version));
        let (bytes, meta) = match text {
            Some(text) => (
                text.clone(),
                save_meta(self.game, text).map_err(CloudError::Other)?,
            ),
            None => tombstone(self.game, slot, self.now_ms),
        };
        let stored = match self
            .backend
            .upload(self.game, slot, bytes.as_bytes(), &meta, &expect)
        {
            Err(CloudError::Conflict { current }) => return Ok(Step::Again(current)),
            stored => stored?,
        };
        let done = match l {
            Some(_) => &mut self.report.uploaded,
            None => &mut self.report.deleted_there,
        };
        done.push(slot.to_owned());
        self.remember(
            slot,
            Synced {
                version: Some(stored.version),
                hash: l,
            },
        )
    }

    /// Records the slot as in step and writes the record at once.
    fn remember(&mut self, slot: &str, synced: Synced) -> Result<Step, CloudError> {
        self.record.set(&self.id, slot, synced);
        let record = &self.record;
        self.store
            .with(|s| record.save(s))
            .map_err(CloudError::Other)?;
        Ok(Step::Done)
    }
}
