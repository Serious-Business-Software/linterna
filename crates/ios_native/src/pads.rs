//! Game controllers from Apple's GameController framework, read by polling once a frame.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol};
use objc2_game_controller::{
    GCController, GCControllerButtonInput, GCControllerDidConnectNotification,
    GCControllerDidDisconnectNotification, GCControllerDirectionPad, GCExtendedGamepad,
};
use std::cell::RefCell;
use std::ptr::NonNull;

thread_local! {
    /// Observer tokens for the connection notifications, kept for the life of the app.
    static OBSERVERS: RefCell<Vec<Retained<objc2::runtime::ProtocolObject<dyn NSObjectProtocol>>>> =
        const { RefCell::new(Vec::new()) };
}

/// Logs controller connections and disconnections to stderr. Polling already finds them; this only makes them
/// visible in the device log, and shows that the framework is delivering its notifications to the app.
pub fn log_connections() {
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the two notification names are framework constants, valid for the life of the process.
    let names = unsafe {
        [
            (GCControllerDidConnectNotification, "connected"),
            (GCControllerDidDisconnectNotification, "disconnected"),
        ]
    };
    for (name, what) in names {
        let block = RcBlock::new(move |_note: NonNull<NSNotification>| {
            eprintln!("game controller {what}");
        });
        // SAFETY: `name` is a valid notification name, no sender object or queue is given (so the block runs on
        // the posting thread, which for these notifications is the main thread), and the block captures only a
        // `&'static str`. The returned token is retained in `OBSERVERS` so the registration stays valid.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
        };
        OBSERVERS.with(|o| o.borrow_mut().push(token));
    }
}

/// One controller with the extended gamepad profile, as read now. Sticks point up for positive y, triggers run
/// from 0 to 1, and `dpad` is up, down, left, right. `id` stays the same while the controller stays connected.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gamepad {
    pub id: u64,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub dpad: [bool; 4],
    pub left_shoulder: bool,
    pub right_shoulder: bool,
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub menu: bool,
    pub options: bool,
    pub left_thumb: bool,
    pub right_thumb: bool,
    pub left_stick: [f32; 2],
    pub right_stick: [f32; 2],
}

fn pressed(button: &GCControllerButtonInput) -> bool {
    // SAFETY: `isPressed` is a read-only property getter on a live button object owned by its gamepad.
    unsafe { button.isPressed() }
}

fn value(button: &GCControllerButtonInput) -> f32 {
    // SAFETY: `value` is a read-only property getter on a live button object owned by its gamepad.
    unsafe { button.value() }
}

fn optional(button: Option<Retained<GCControllerButtonInput>>) -> bool {
    button.is_some_and(|b| pressed(&b))
}

fn stick(pad: &GCControllerDirectionPad) -> [f32; 2] {
    // SAFETY: `xAxis` and `yAxis` return the pad's own axis objects and `value` reads their current position;
    // all are read-only getters on live objects.
    unsafe { [pad.xAxis().value(), pad.yAxis().value()] }
}

fn read(id: u64, pad: &GCExtendedGamepad) -> Gamepad {
    // SAFETY: every call below is a read-only property getter of `GCExtendedGamepad` or `GCControllerDirectionPad`
    // returning an element object the gamepad owns; the gamepad is alive for the whole block because `pad` borrows
    // a `Retained` reference to it, and these getters are documented for use on the main thread, where this runs.
    unsafe {
        let dpad = pad.dpad();
        Gamepad {
            id,
            a: pressed(&pad.buttonA()),
            b: pressed(&pad.buttonB()),
            x: pressed(&pad.buttonX()),
            y: pressed(&pad.buttonY()),
            dpad: [
                pressed(&dpad.up()),
                pressed(&dpad.down()),
                pressed(&dpad.left()),
                pressed(&dpad.right()),
            ],
            left_shoulder: pressed(&pad.leftShoulder()),
            right_shoulder: pressed(&pad.rightShoulder()),
            left_trigger: value(&pad.leftTrigger()),
            right_trigger: value(&pad.rightTrigger()),
            menu: pressed(&pad.buttonMenu()),
            options: optional(pad.buttonOptions()),
            left_thumb: optional(pad.leftThumbstickButton()),
            right_thumb: optional(pad.rightThumbstickButton()),
            left_stick: stick(&pad.leftThumbstick()),
            right_stick: stick(&pad.rightThumbstick()),
        }
    }
}

/// Appends every connected controller that has the extended gamepad profile. Controllers with only the micro
/// profile (the Siri Remote) are left out.
pub fn poll(out: &mut Vec<Gamepad>) {
    // SAFETY: `controllers` is a class method that returns the framework's current list of connected controllers
    // as a new retained array; it takes no arguments and is called on the main thread.
    let controllers = unsafe { GCController::controllers() };
    for controller in controllers.iter() {
        // SAFETY: a read-only getter on a controller from the list above, which the array keeps alive.
        let Some(pad) = (unsafe { controller.extendedGamepad() }) else {
            continue;
        };
        // The object's address identifies the controller for as long as it stays connected and retained.
        let id = Retained::as_ptr(&controller) as usize as u64;
        out.push(read(id, &pad));
    }
}

thread_local! {
    /// The on-screen virtual controller, kept connected for the life of the app once shown.
    static VIRTUAL: RefCell<Option<Retained<objc2::runtime::AnyObject>>> = const { RefCell::new(None) };
}

/// Shows Apple's on-screen virtual controller (`GCVirtualController`, iOS 15 and later) with a left stick and the
/// A and B buttons (it refuses a Menu button). It connects as an ordinary extended gamepad, so it exercises the
/// whole controller path in the simulator, where real controllers are hard to attach. The class is looked up by
/// name because the `objc2` bindings are generated from the macOS headers, where it does not exist. Returns false
/// when it is unavailable.
pub fn show_virtual_controller() -> bool {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::{NSSet, NSString};
    use objc2_game_controller::{GCInputButtonA, GCInputButtonB, GCInputLeftThumbstick};
    let (Some(config_class), Some(controller_class)) = (
        AnyClass::get(c"GCVirtualControllerConfiguration"),
        AnyClass::get(c"GCVirtualController"),
    ) else {
        return false;
    };
    // SAFETY: the element names are framework constants, valid for the life of the process (`None` only before
    // iOS 14, which this app does not support).
    let names: Vec<&NSString> = unsafe { [GCInputLeftThumbstick, GCInputButtonA, GCInputButtonB] }
        .into_iter()
        .flatten()
        .collect();
    let elements = NSSet::from_slice(&names);
    // SAFETY: `new` on `GCVirtualControllerConfiguration` returns a retained configuration; `setElements:` takes an
    // `NSSet<NSString>` of element names; `virtualControllerWithConfiguration:` returns a retained controller; and
    // `connectWithReplyHandler:` accepts a nil block. The classes were found above, and the argument and return
    // types match the documented signatures. Runs on the main thread, as the virtual controller requires.
    unsafe {
        let config: Retained<AnyObject> = msg_send![config_class, new];
        let _: () = msg_send![&*config, setElements: &*elements];
        let controller: Retained<AnyObject> =
            msg_send![controller_class, virtualControllerWithConfiguration: &*config];
        let none: Option<&block2::DynBlock<dyn Fn(*mut AnyObject)>> = None;
        let _: () = msg_send![&*controller, connectWithReplyHandler: none];
        VIRTUAL.with(|v| *v.borrow_mut() = Some(controller));
    }
    true
}
