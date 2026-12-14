//! Android audio focus and noisy-route notifications queued from `MainActivity` and drained once per frame
//! by the runtime runner for `audio::SessionPolicy`.

use std::sync::Mutex;

/// An Android audio session change reported from `AudioManager` / `BroadcastReceiver`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    InterruptionBegan,
    InterruptionEnded,
    RouteChanged,
    SecondaryAudioStarted,
    SecondaryAudioEnded,
}

static NOTES: Mutex<Vec<Note>> = Mutex::new(Vec::new());

/// Queues a session note from a JNI integer code:
/// `1` = InterruptionBegan, `2` = InterruptionEnded, `3` = RouteChanged,
/// `4` = SecondaryAudioStarted, `5` = SecondaryAudioEnded.
pub fn push_code(code: i32) {
    let note = match code {
        1 => Note::InterruptionBegan,
        2 => Note::InterruptionEnded,
        3 => Note::RouteChanged,
        4 => Note::SecondaryAudioStarted,
        5 => Note::SecondaryAudioEnded,
        _ => return,
    };
    if let Ok(mut guard) = NOTES.lock() {
        guard.push(note);
    }
}

/// Drains every pending session note since the previous poll.
pub fn drain(out: &mut Vec<Note>) {
    if let Ok(mut guard) = NOTES.lock() {
        out.append(&mut *guard);
    }
}
