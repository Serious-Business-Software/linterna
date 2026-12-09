//! The app's `AVAudioSession`: its category, and the notifications that say audio was interrupted, moved or reset.
//! The notifications are queued here and drained by the runner once a frame, which acts on them through the
//! `audio` crate's session policy.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_avf_audio::{
    AVAudioSession, AVAudioSessionCategoryAmbient, AVAudioSessionInterruptionNotification,
    AVAudioSessionInterruptionTypeKey, AVAudioSessionMediaServicesWereResetNotification,
    AVAudioSessionRouteChangeNotification, AVAudioSessionRouteChangeReasonKey,
    AVAudioSessionSilenceSecondaryAudioHintNotification,
    AVAudioSessionSilenceSecondaryAudioHintTypeKey,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNumber, NSObjectProtocol, NSOperationQueue, NSString,
};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::Mutex;

/// A change to the audio session, as the system reported it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    InterruptionBegan,
    InterruptionEnded,
    /// The `AVAudioSessionRouteChangeReason` value: 1 new device, 2 old device unavailable, 3 category change,
    /// 8 route configuration change, and others.
    RouteChanged(usize),
    MediaServicesReset,
    /// Another app's audio started (true) or stopped (false), and game music should give way to it.
    OtherAudio(bool),
    /// `configure` finished, with the error text if the system refused.
    Configured(Result<(), String>),
}

/// Notes from the notification blocks (main thread) and from `configure`'s worker thread.
static NOTES: Mutex<Vec<Note>> = Mutex::new(Vec::new());

fn push(note: Note) {
    if let Ok(mut notes) = NOTES.lock() {
        notes.push(note);
    }
}

thread_local! {
    static OBSERVERS: RefCell<Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>> =
        const { RefCell::new(Vec::new()) };
}

/// Sets the Ambient category and activates the session on a worker thread, then queues `Note::Configured` and
/// the current `Note::OtherAudio`. Ambient is the usual choice for a game whose sound is not the point of the app:
/// the Ring/Silent switch and the screen lock silence it, and it mixes with whatever the player is listening to
/// rather than stopping it. These calls can block while the system sets up audio, so they stay off the main thread
/// (iOS 27 reports them as a hang risk there); `AVAudioSession` may be used from any thread.
pub fn configure() {
    std::thread::spawn(|| {
        let result = set_up();
        push(Note::Configured(result));
        // SAFETY: a read-only property of the process's shared session, which is thread safe.
        let other =
            unsafe { AVAudioSession::sharedInstance().secondaryAudioShouldBeSilencedHint() };
        push(Note::OtherAudio(other));
    });
}

/// Queues `Note::OtherAudio` with whether another app's audio is playing now, read on a worker thread.
pub fn check_other_audio() {
    std::thread::spawn(|| {
        // SAFETY: as in `configure`.
        let other =
            unsafe { AVAudioSession::sharedInstance().secondaryAudioShouldBeSilencedHint() };
        push(Note::OtherAudio(other));
    });
}

fn set_up() -> Result<(), String> {
    // SAFETY: `sharedInstance` returns the process's session, which is thread safe; the category is a framework
    // constant valid for the life of the process; `setCategory:error:` and `setActive:error:` take those arguments
    // and report failure through the returned error.
    unsafe {
        let session = AVAudioSession::sharedInstance();
        if let Some(ambient) = AVAudioSessionCategoryAmbient {
            session
                .setCategory_error(ambient)
                .map_err(|e| e.localizedDescription().to_string())?;
        }
        session
            .setActive_error(true)
            .map_err(|e| e.localizedDescription().to_string())
    }
}

fn number(note: &NSNotification, key: Option<&NSString>) -> Option<usize> {
    let info = note.userInfo()?;
    let value = info.objectForKey(key?)?;
    Some(value.downcast::<NSNumber>().ok()?.unsignedIntegerValue())
}

/// Starts queueing session notifications for `drain`. Call once.
pub fn observe() {
    let center = NSNotificationCenter::defaultCenter();
    let main = NSOperationQueue::mainQueue();
    // SAFETY: the names and user info keys are framework constants, valid for the life of the process.
    let (interruption, route, reset, hint, kind_key, reason_key, hint_key) = unsafe {
        (
            AVAudioSessionInterruptionNotification,
            AVAudioSessionRouteChangeNotification,
            AVAudioSessionMediaServicesWereResetNotification,
            AVAudioSessionSilenceSecondaryAudioHintNotification,
            AVAudioSessionInterruptionTypeKey,
            AVAudioSessionRouteChangeReasonKey,
            AVAudioSessionSilenceSecondaryAudioHintTypeKey,
        )
    };
    type Read = Box<dyn Fn(&NSNotification) -> Option<Note>>;
    let watched: [(_, Read); 4] = [
        (
            interruption,
            Box::new(move |n| {
                // AVAudioSessionInterruptionType: 1 began, 0 ended.
                Some(match number(n, kind_key)? {
                    1 => Note::InterruptionBegan,
                    _ => Note::InterruptionEnded,
                })
            }),
        ),
        (
            route,
            Box::new(move |n| Some(Note::RouteChanged(number(n, reason_key)?))),
        ),
        (reset, Box::new(|_| Some(Note::MediaServicesReset))),
        (
            hint,
            // AVAudioSessionSilenceSecondaryAudioHintType: 1 begin, 0 end.
            Box::new(move |n| Some(Note::OtherAudio(number(n, hint_key)? == 1))),
        ),
    ];
    for (name, read) in watched {
        let Some(name) = name else { continue };
        let block = RcBlock::new(move |note: NonNull<NSNotification>| {
            // SAFETY: the notification center passes a live notification for the duration of the call.
            let note = unsafe { note.as_ref() };
            if let Some(n) = read(note) {
                push(n);
            }
        });
        // SAFETY: `name` is a valid notification name and no sender is given. The main queue runs the block on
        // the main thread (some session notifications are posted from others), in order with the frames that
        // drain the queue. The token is retained in `OBSERVERS` so the registration stays valid.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(name), None, Some(&main), &block)
        };
        OBSERVERS.with(|o| o.borrow_mut().push(token));
    }
}

/// Moves the notes queued since the last call into `out`, oldest first.
pub fn drain(out: &mut Vec<Note>) {
    if let Ok(mut notes) = NOTES.lock() {
        out.append(&mut notes);
    }
}
