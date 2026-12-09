//! A hardware keyboard (an iPad's Magic Keyboard or any Bluetooth or USB keyboard) through `GCKeyboard`, read by
//! polling the keys the engine knows. Keys are named by USB HID usage, which is what `GCKeyCode` values are.

use objc2_game_controller::GCKeyboard;

/// Appends each of `usages` that is held now. Appends nothing when no keyboard is connected.
pub fn held(usages: &[u16], out: &mut Vec<u16>) {
    // SAFETY: `coalescedKeyboard` is a class getter returning the combined keyboard, or nil when none is
    // connected; `keyboardInput` and `isAnyKeyPressed` are read-only getters on that live object. Main thread.
    let Some(input) = (unsafe { GCKeyboard::coalescedKeyboard().and_then(|k| k.keyboardInput()) })
    else {
        return;
    };
    // SAFETY: as above, a read-only getter.
    if !unsafe { input.isAnyKeyPressed() } {
        return;
    }
    for &usage in usages {
        // SAFETY: `buttonForKeyCode:` takes any key code and returns nil for one the keyboard lacks; `isPressed` is
        // a read-only getter on the returned button, which the keyboard owns.
        if unsafe {
            input
                .buttonForKeyCode(usage as isize)
                .is_some_and(|b| b.isPressed())
        } {
            out.push(usage);
        }
    }
}
