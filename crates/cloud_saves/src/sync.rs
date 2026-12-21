//! Sync: brings one game's local slots and a backend into step, slot by slot, deciding by content hash.
//!
//! For each slot, with L the local content, R the cloud's and B what both held when last in step (the record):
//! L = R is recorded and nothing moves (this also heals a crash between a transfer and the record write). If only
//! one side changed since B, the change goes to the other side: an upload names the version it replaces, and a
//! download replaces the local slot only if it still holds what sync read. A delete travels as a tombstone, and
//! only a sound tombstone deletes a local save: a slot missing from the cloud is uploaded again, never taken as a
//! delete. If both changed, a change beats a delete; two changes are a conflict, which the later save wins (by its
//! save time, then its hash) on both sides while the other is kept here as a conflict copy (see
//! `Saves::conflicts`). A remote delete also keeps the deleted local save as a conflict copy. On a backend without
//! conditional writes, every local save that sync replaces is first kept as a conflict copy. At most
//! [`MAX_COPIES`] conflict copies are kept per slot (the one just made and the newest others). The store is locked only for each local
//! read and each compare and replace, never across a backend call.

use crate::content::{save_meta, tombstone, verify};
use crate::record::{SyncRecord, Synced};
use crate::{CloudBackend, CloudError, Content, Expect, RemoteSlot};
use game::save::{SaveStore, SharedStore, conflict_name, parse_conflict_name, valid_slot};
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
    /// Changed on both sides: the later save won and the other was kept here as a conflict copy.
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

/// How many conflict copies of a slot are kept locally: the one just made and the newest others.
pub const MAX_COPIES: usize = 3;

struct Run<'a, S, B: ?Sized> {
    game: &'a str,
    conditional: bool,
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
        conditional: backend.capabilities().conditional_writes,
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
            (Some(theirs), false, true) => self.pull(slot, &text, theirs, false),
            (theirs, false, _) | (theirs, true, false) => self.push(slot, &text, l, theirs),
            (Some(theirs), true, true) if l.is_none() => self.pull(slot, &text, theirs, false),
            (theirs, true, true) if r.is_none() => self.push(slot, &text, l, theirs),
            (Some(theirs), _, _) => self.resolve(slot, &text, l, theirs),
            (None, _, _) => Ok(Step::Done),
        }
    }

    /// Two different saves: the later one wins on both sides, and the other is kept here as a conflict copy.
    fn resolve(
        &mut self,
        slot: &str,
        text: &Option<String>,
        l: Option<String>,
        theirs: RemoteSlot,
    ) -> Result<Step, CloudError> {
        let mine = text.as_deref().map(|t| save_meta(self.game, t));
        let mine = mine.transpose().map_err(CloudError::Other)?;
        let ours = mine.as_ref().map(|m| (m.saved_at_ms, &m.content_hash));
        let theirs_key = (theirs.meta.saved_at_ms, &theirs.meta.content_hash);
        if !self.report.conflicts.iter().any(|c| c == slot) {
            self.report.conflicts.push(slot.to_owned());
        }
        if ours < Some(theirs_key) {
            return self.pull(slot, text, theirs, true);
        }
        let (fresh, content, copy) = match self.fetch(slot, &theirs)? {
            Ok(fetched) => fetched,
            Err(step) => return Ok(step),
        };
        if let Content::Save(hash) = content {
            let name = conflict_name(slot, fresh.meta.saved_at_ms, &hash);
            let current = l.as_deref();
            let kept = self.store.with(|s| {
                s.write(&name, &copy)?;
                prune(s, slot, &name, current)
            });
            kept.map_err(CloudError::Other)?;
        }
        self.push(slot, text, l, Some(fresh))
    }

    /// Downloads and checks what `theirs` describes; a step instead if it changed since or is damaged (reported).
    #[allow(clippy::type_complexity)]
    fn fetch(
        &mut self,
        slot: &str,
        theirs: &RemoteSlot,
    ) -> Result<Result<(RemoteSlot, Content, String), Step>, CloudError> {
        let Some((fresh, bytes)) = self.backend.download(self.game, slot)? else {
            return Ok(Err(Step::Again(None)));
        };
        if fresh.meta.content_hash != theirs.meta.content_hash
            || fresh.meta.tombstone != theirs.meta.tombstone
        {
            return Ok(Err(Step::Again(Some(fresh))));
        }
        let checked = verify(self.game, &fresh, &bytes).and_then(|c| {
            String::from_utf8(bytes)
                .map(|t| (c, t))
                .map_err(|e| e.to_string())
        });
        match checked {
            Ok((content, text)) => Ok(Ok((fresh, content, text))),
            Err(why) => {
                self.report.damaged.push((slot.to_owned(), why));
                Ok(Err(Step::Done))
            }
        }
    }

    /// Takes the cloud's slot, checked, if the local slot still holds `text`; the local save is kept as a conflict
    /// copy first when `keep` is set, when the cloud deleted the slot, or when the backend has no conditional writes.
    fn pull(
        &mut self,
        slot: &str,
        text: &Option<String>,
        theirs: RemoteSlot,
        keep: bool,
    ) -> Result<Step, CloudError> {
        let (fresh, content, new) = match self.fetch(slot, &theirs)? {
            Ok(fetched) => fetched,
            Err(step) => return Ok(step),
        };
        let deleting = matches!(content, Content::Deleted);
        let copy = match text {
            Some(text) if keep || deleting || !self.conditional => {
                let meta = save_meta(self.game, text).map_err(CloudError::Other)?;
                Some(conflict_name(slot, meta.saved_at_ms, &meta.content_hash))
            }
            _ => None,
        };
        let current = match &content {
            Content::Save(hash) => Some(hash.as_str()),
            Content::Deleted => None,
        };
        let replaced = self.store.with(|s| {
            if s.read(slot)? != *text {
                return Ok(false);
            }
            if let (Some(name), Some(text)) = (&copy, text) {
                s.write(name, text)?;
                prune(s, slot, name, current)?;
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

/// Keeps [`MAX_COPIES`] conflict copies of `slot`: `new`, which was just written and may be the last trace of its save
/// however old that is, and the newest others, dropping first those that match `current` (if any), the save the slot
/// now holds.
fn prune<S: SaveStore>(
    s: &mut S,
    slot: &str,
    new: &str,
    current: Option<&str>,
) -> Result<(), String> {
    let mut copies: Vec<(bool, u64, String)> = (s.slots()?.into_iter())
        .filter_map(|name| {
            let (of, ms, short) = parse_conflict_name(&name)?;
            let is_current = current.is_some_and(|h| !short.is_empty() && h.starts_with(&short));
            (of == slot && name != new).then_some((is_current, ms, name))
        })
        .collect();
    copies.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let extra = copies.len().saturating_sub(MAX_COPIES - 1);
    for (_, _, name) in copies.into_iter().take(extra) {
        s.remove(&name)?;
    }
    Ok(())
}
