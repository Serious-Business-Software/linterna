//! The phone's motion sensors, which `MainActivity` listens to while the game is in front.

use jni::objects::JValue;
use jni::{jni_sig, jni_str};
use std::sync::Mutex;

/// More events than this waiting means nobody reads them; some seconds of all the sensors.
const MOST_WAITING: usize = 1024;

/// One `SensorEvent`, with the sensor as `MainActivity` numbers it.
#[derive(Clone, Copy, Debug)]
pub struct Event {
    /// 0 gravity, 1 gyroscope, 2 linear acceleration, 3 accelerometer.
    pub sensor: i32,
    pub values: [f32; 3],
    /// `SensorEvent.timestamp`, in nanoseconds.
    pub nanos: i64,
    /// `Display.getRotation()` when the event came. It comes with every event because a half turn of the screen
    /// changes no window size.
    pub rotation: i32,
}

static WAITING: Mutex<Vec<Event>> = Mutex::new(Vec::new());

pub(crate) fn push(event: Event) {
    if let Ok(mut waiting) = WAITING.lock()
        && waiting.len() < MOST_WAITING
    {
        waiting.push(event);
    }
}

/// Moves the events that came since the last call into `into`, oldest first.
pub fn poll(into: &mut Vec<Event>) {
    if let Ok(mut waiting) = WAITING.lock() {
        into.append(&mut waiting);
    }
}

/// Starts or stops listening. An activity generated before motion was added has no `setMotion`: that is logged, and
/// no event comes.
pub fn listen(on: bool) {
    if let Ok(mut waiting) = WAITING.lock() {
        waiting.clear();
    }
    let _ = crate::app::with_activity(|env, activity| {
        env.call_method(
            activity,
            jni_str!("setMotion"),
            jni_sig!("(Z)V"),
            &[JValue::Bool(on)],
        )?;
        Ok(())
    });
}
