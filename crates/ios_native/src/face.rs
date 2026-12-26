//! The player's face through ARKit's face tracking, polled once a frame. The camera's pictures stay inside ARKit:
//! only where the head and eyes are comes out. The framework is loaded when a game first asks, so no app links to it
//! and one that never asks never loads it.

use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{msg_send, sel};
use objc2_foundation::NSString;
use std::arch::aarch64::float32x4_t;
use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_int, c_void};

const RTLD_LAZY: c_int = 1;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn objc_msgSend();
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// What a getter of a `simd_float4x4` returns, as its columns. They come back in the first four vector registers, and
/// Rust looks for a struct of vectors in memory instead, so the call is written out.
///
/// # Safety
///
/// `object` must have a method `getter` that takes nothing and returns a `simd_float4x4`.
unsafe fn matrix(object: &AnyObject, getter: Sel) -> [[f32; 4]; 4] {
    let (a, b, c, d): (float32x4_t, float32x4_t, float32x4_t, float32x4_t);
    // SAFETY: this is a call by the platform's C rules: the object and the selector in the first two registers, and
    // every register a call may change marked so. The caller promises what comes back. Four vectors are 16 `f32`s.
    unsafe {
        std::arch::asm!(
            "bl {send}",
            send = sym objc_msgSend,
            inout("x0") std::ptr::from_ref(object) => _,
            inout("x1") std::mem::transmute::<Sel, *const c_void>(getter) => _,
            out("v0") a,
            out("v1") b,
            out("v2") c,
            out("v3") d,
            clobber_abi("C"),
        );
        std::mem::transmute([a, b, c, d])
    }
}

/// A face in view. Each matrix is its columns.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub camera: [[f32; 4]; 4],
    pub face: [[f32; 4]; 4],
    /// Left and right.
    pub eyes: [[[f32; 4]; 4]; 2],
    /// How closed the left and right eyes are, from 0 to 1.
    pub closed: [f32; 2],
    /// Seconds since the phone started.
    pub timestamp: f64,
}

/// The app's one session.
struct Tracker {
    session: Retained<AnyObject>,
    configuration: Retained<AnyObject>,
    face_class: &'static AnyClass,
    /// The keys of the left and right eyes' blinks.
    blinks: [Retained<NSString>; 2],
    running: bool,
}

enum Camera {
    Untried,
    Missing,
    Ready(Tracker),
}

thread_local! {
    static CAMERA: RefCell<Camera> = const { RefCell::new(Camera::Untried) };
}

/// The latest sight of the face, starting the camera if it is not running; iOS asks the player the first time. `None`
/// with no face in view, when the player has refused, and on a device that cannot track faces.
pub fn read() -> Option<Sample> {
    CAMERA.with_borrow_mut(|camera| {
        if matches!(camera, Camera::Untried) {
            *camera = tracker().map_or(Camera::Missing, Camera::Ready);
        }
        let Camera::Ready(tracker) = camera else {
            return None;
        };
        if !tracker.running {
            // SAFETY: `session` is a live `ARSession` used on the main thread, and the method takes a configuration.
            let _: () = unsafe {
                msg_send![&*tracker.session, runWithConfiguration: &*tracker.configuration]
            };
            tracker.running = true;
        }
        // ARKit has few frames to go round, so this one is let go before the function returns.
        autoreleasepool(|_| tracker.sample())
    })
}

/// Stops the camera, for the background. The next [`read`] starts it again.
pub fn stop() {
    CAMERA.with_borrow_mut(|camera| {
        if let Camera::Ready(tracker @ Tracker { running: true, .. }) = camera {
            // SAFETY: `session` is a live `ARSession` used on the main thread; the method takes nothing.
            let _: () = unsafe { msg_send![&*tracker.session, pause] };
            tracker.running = false;
        }
    });
}

impl Tracker {
    fn sample(&self) -> Option<Sample> {
        // SAFETY: `currentFrame`, `camera`, `anchors` and `blendShapes` are getters whose objects are retained here,
        // and `anchors` is an array read inside its bounds. Only an `ARFaceAnchor` is asked for a face's parts. Each
        // `transform` getter returns a `simd_float4x4`, and a blend shape is an `NSNumber`.
        unsafe {
            let frame: Option<Retained<AnyObject>> = msg_send![&*self.session, currentFrame];
            let frame = frame?;
            let camera: Retained<AnyObject> = msg_send![&*frame, camera];
            let anchors: Retained<AnyObject> = msg_send![&*frame, anchors];
            let count: usize = msg_send![&*anchors, count];
            for i in 0..count {
                let anchor: Retained<AnyObject> = msg_send![&*anchors, objectAtIndex: i];
                let is_face: bool = msg_send![&*anchor, isKindOfClass: self.face_class];
                if !is_face || !msg_send![&*anchor, isTracked] {
                    continue;
                }
                let camera = matrix(&camera, sel!(transform));
                let face = matrix(&anchor, sel!(transform));
                let left = matrix(&anchor, sel!(leftEyeTransform));
                let right = matrix(&anchor, sel!(rightEyeTransform));
                let shapes: Retained<AnyObject> = msg_send![&*anchor, blendShapes];
                let closed = [0, 1].map(|eye: usize| {
                    let number: Option<Retained<AnyObject>> =
                        msg_send![&*shapes, objectForKey: &*self.blinks[eye]];
                    number.map_or(0.0, |number| msg_send![&*number, floatValue])
                });
                return Some(Sample {
                    camera,
                    face,
                    eyes: [left, right],
                    closed,
                    timestamp: msg_send![&*frame, timestamp],
                });
            }
            None
        }
    }
}

/// The session, or `None` with a line in the log when the app cannot use one.
fn tracker() -> Option<Tracker> {
    if !crate::has_usage_text("NSCameraUsageDescription") {
        // Apple ends an app that opens the camera without this text.
        eprintln!(
            "no face: the app has no NSCameraUsageDescription; set `camera` under [package.metadata.linterna]"
        );
        return None;
    }
    let path = c"/System/Library/Frameworks/ARKit.framework/ARKit";
    // SAFETY: `path` is a NUL-terminated string naming a system framework, which stays loaded for the process.
    let library = unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
    let class = AnyClass::get(c"ARFaceTrackingConfiguration")?;
    // SAFETY: `isSupported` is a class getter for a `BOOL`.
    let supported: bool = unsafe { msg_send![class, isSupported] };
    if !supported {
        eprintln!("no face: this device cannot track faces");
        return None;
    }
    let blinks = [
        constant(library, c"ARBlendShapeLocationEyeBlinkLeft")?,
        constant(library, c"ARBlendShapeLocationEyeBlinkRight")?,
    ];
    let session_class = AnyClass::get(c"ARSession")?;
    // SAFETY: `new` returns a retained object of each class, and the setter takes a `BOOL`.
    let (session, configuration) = unsafe {
        let session: Retained<AnyObject> = msg_send![session_class, new];
        let configuration: Retained<AnyObject> = msg_send![class, new];
        let _: () = msg_send![&*configuration, setLightEstimationEnabled: false];
        (session, configuration)
    };
    Some(Tracker {
        session,
        configuration,
        face_class: AnyClass::get(c"ARFaceAnchor")?,
        blinks,
        running: false,
    })
}

/// A string constant a framework exports.
fn constant(library: *mut c_void, name: &CStr) -> Option<Retained<NSString>> {
    if library.is_null() {
        return None;
    }
    // SAFETY: `library` came from `dlopen` and `name` is NUL-terminated. The symbol is a constant `NSString *` that
    // lives as long as the framework, so it can be read and retained.
    unsafe {
        let symbol = dlsym(library, name.as_ptr()).cast::<*mut NSString>();
        Retained::retain(*symbol.as_ref()?)
    }
}
