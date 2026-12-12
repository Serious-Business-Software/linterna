//! The window's saves can carry a sync task, which runs on its own thread at the start and after writes, and whose
//! toast lines come back to the frame.

use game::save::{MemoryStore, SaveInfo, SaveStore, SharedStore};
use runtime::game_saves::{SaveAction, SaveWriter, SyncTask};
use std::sync::mpsc;
use std::time::Duration;

fn info(slot: &str) -> SaveInfo {
    SaveInfo {
        slot: slot.into(),
        game_version: String::new(),
        state_version: 1,
        tick: 0,
        saved_at_ms: 0,
        label: String::new(),
    }
}

#[test]
fn the_sync_task_runs_at_the_start_and_after_writes() {
    let store = SharedStore::new(MemoryStore::default());
    let mut target = store.clone();
    let (calls, seen) = mpsc::channel();
    let task: SyncTask = Box::new(move |wrote| {
        calls.send(wrote).unwrap();
        vec![["Cloud saves".to_string(), format!("wrote {wrote}")]]
    });
    let mut writer = SaveWriter::with_sync(
        Box::new(move |slot, text| {
            target
                .write(slot, text)
                .map_err(game::save::SaveError::Store)
        }),
        Some(task),
    );
    assert_eq!(seen.recv_timeout(Duration::from_secs(5)), Ok(false));
    writer.send(SaveAction::Save("quick"), "text".into(), info("quick"));
    assert_eq!(writer.finished(true).len(), 1);
    assert_eq!(seen.recv_timeout(Duration::from_secs(5)), Ok(true));
    assert_eq!(store.read("quick").unwrap().as_deref(), Some("text"));
    let mut notes = Vec::new();
    for _ in 0..100 {
        notes.extend(writer.notes());
        if notes.len() >= 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(notes[0][1], "wrote false");
    assert_eq!(notes[1][1], "wrote true");
}

#[test]
fn a_writer_without_a_task_has_no_notes() {
    let mut writer = SaveWriter::new(Box::new(|_, _| Ok(())));
    writer.send(SaveAction::Save("quick"), "text".into(), info("quick"));
    assert_eq!(writer.finished(true).len(), 1);
    assert!(writer.notes().is_empty());
}
