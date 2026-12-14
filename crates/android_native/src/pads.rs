//! Gamepad state pushed from `MainActivity` (`KeyEvent` / `MotionEvent` / `InputDeviceListener`) and polled
//! once per frame by `runtime`'s `SnapshotPads`.

use std::sync::Mutex;

/// One connected Android gamepad's current state. Sticks are normalized with up positive; triggers run `0.0..=1.0`.
#[derive(Clone, Debug, PartialEq)]
pub struct PadState {
    pub id: u64,
    pub name: String,
    /// Bitmask:
    /// 0=South(A), 1=East(B), 2=West(X), 3=North(Y),
    /// 4=LeftBumper(L1), 5=RightBumper(R1), 6=Select, 7=Start,
    /// 8=DPadUp, 9=DPadDown, 10=DPadLeft, 11=DPadRight,
    /// 12=LeftThumb(L3), 13=RightThumb(R3).
    pub buttons: u32,
    /// `[left_x, left_y, right_x, right_y, left_trigger, right_trigger]`.
    pub axes: [f32; 6],
}

static PADS: Mutex<Vec<PadState>> = Mutex::new(Vec::new());

/// Updates or inserts a gamepad's snapshot by Android `InputDevice.id`.
pub fn update(id: i32, name: String, buttons: u32, axes: [f32; 6]) {
    if id < 0 {
        return;
    }
    let id = id as u64;
    let Ok(mut guard) = PADS.lock() else {
        return;
    };
    if let Some(existing) = guard.iter_mut().find(|p| p.id == id) {
        existing.name = name;
        existing.buttons = buttons;
        existing.axes = axes;
    } else {
        crate::app::log_info(&format!("gamepad connected id={id} name={name}"));
        guard.push(PadState {
            id,
            name,
            buttons,
            axes,
        });
    }
}

/// Removes a disconnected gamepad by Android `InputDevice.id`.
pub fn remove(id: i32) {
    if id < 0 {
        return;
    }
    let id = id as u64;
    if let Ok(mut guard) = PADS.lock() {
        let before = guard.len();
        guard.retain(|p| p.id != id);
        if guard.len() != before {
            crate::app::log_info(&format!("gamepad disconnected id={id}"));
        }
    }
}

/// Copies every connected gamepad's snapshot into `out`.
pub fn poll(out: &mut Vec<PadState>) {
    if let Ok(guard) = PADS.lock() {
        out.extend(guard.iter().cloned());
    }
}
