//! The UIKit scene life cycle (F-155). Apps built with the iOS 27 SDK must adopt scenes or they fail to launch, and
//! winit 0.30 makes a plain `UIWindow` with no scene. The Info.plist names `LinternaSceneDelegate` as the scene
//! delegate; when UIKit connects the app's window scene, the game's window is moved into it and shown. The window may
//! be made before or after the scene connects, so whichever comes second does the attaching.

use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, AnyProtocol, Bool, Imp, NSObject, Sel};
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::NonNull;

/// `UIEdgeInsets` on 64-bit iOS (`CGFloat` = `f64`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct UiEdgeInsets {
    top: f64,
    left: f64,
    bottom: f64,
    right: f64,
}

// SAFETY: Matches Apple's `UIEdgeInsets` C struct `{ CGFloat top, left, bottom, right; }` on aarch64 iOS.
unsafe impl Encode for UiEdgeInsets {
    const ENCODING: Encoding = Encoding::Struct(
        "UIEdgeInsets",
        &[f64::ENCODING, f64::ENCODING, f64::ENCODING, f64::ENCODING],
    );
}

thread_local! {
    /// The connected window scene, once UIKit has connected it.
    static SCENE: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    /// The game's `UIWindow`, once the runner has made it.
    static WINDOW: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    /// The game's `UIView`, whose `safeAreaInsets` always match the active landscape/portrait orientation.
    static VIEW: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    /// What the game's view controller answers to `prefersInterfaceOrientationLocked`.
    static HOLD: Cell<bool> = const { Cell::new(false) };
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this class has no instance variables and no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "LinternaSceneDelegate"]
    struct SceneDelegate;

    impl SceneDelegate {
        // SAFETY: the signature matches `-[UISceneDelegate scene:willConnectToSession:options:]`: three object
        // arguments and no return value.
        #[unsafe(method(scene:willConnectToSession:options:))]
        fn will_connect(&self, scene: &AnyObject, _session: &AnyObject, _options: &AnyObject) {
            SCENE.with(|s| *s.borrow_mut() = Some(scene.retain()));
            attach();
        }
    }
);

/// Registers the scene delegate class with the Objective-C runtime, so UIKit can find it by the name in the
/// Info.plist. Call before the event loop starts.
pub fn register() {
    let class = SceneDelegate::class();
    // UIKit refuses a delegate class that does not declare the protocol. The protocol has no Rust binding here, so
    // it is looked up by name and added to the class at run time.
    let Some(protocol) = AnyProtocol::get(c"UIWindowSceneDelegate") else {
        eprintln!("UIWindowSceneDelegate is not available");
        return;
    };
    if !class.conforms_to(protocol) {
        // SAFETY: both pointers come from the Objective-C runtime and stay valid for the life of the process, the
        // class is registered, and adding a protocol only records conformance. The delegate implements the one
        // method UIKit needs; the protocol's other methods are optional.
        unsafe { objc2::ffi::class_addProtocol(std::ptr::from_ref(class).cast_mut(), protocol) };
    }
}

/// Hands over the game's window by its `UIView` (from winit's window handle) and shows it in the scene once both
/// exist.
pub fn set_view(view: NonNull<c_void>) {
    // SAFETY: `view` is the live `UIView` winit made for the game's window, valid while the window exists, and
    // `window` is a read-only getter returning the `UIWindow` that holds it (nil before it is in one).
    let (retained_view, window): (Retained<AnyObject>, Option<Retained<AnyObject>>) = unsafe {
        let view: &AnyObject = view.cast().as_ref();
        (view.retain(), msg_send![view, window])
    };
    VIEW.with(|v| *v.borrow_mut() = Some(retained_view));
    WINDOW.with(|w| *w.borrow_mut() = window);
    attach();
}

/// Keeps the screen on while the app is in front, or lets it dim and lock by itself again. Call on the main thread.
/// Returns what UIKit then says, or `None` without an application.
pub fn keep_awake(on: bool) -> Option<bool> {
    let class = objc2::runtime::AnyClass::get(c"UIApplication")?;
    // SAFETY: called on the main thread. `sharedApplication` returns the running application or nil, and
    // `idleTimerDisabled` is its `BOOL` property.
    unsafe {
        let app: Option<Retained<AnyObject>> = msg_send![class, sharedApplication];
        let app = app?;
        let _: () = msg_send![&*app, setIdleTimerDisabled: objc2::runtime::Bool::new(on)];
        let now: objc2::runtime::Bool = msg_send![&*app, isIdleTimerDisabled];
        Some(now.as_bool())
    }
}

/// Whether UIKit has connected a window scene (for logs and checks).
pub fn connected() -> bool {
    SCENE.with(|s| s.borrow().is_some())
}

/// How the screen is turned, as a `UIInterfaceOrientation`, once a window scene is connected. Read it each frame: a
/// half turn changes it and nothing else.
pub fn interface_orientation() -> Option<isize> {
    let scene = SCENE.with(|s| s.borrow().clone())?;
    // SAFETY: `scene` is a live UIKit object used on the main thread. `interfaceOrientation` is a getter that exists
    // only on `UIWindowScene`. The scene delegate is handed a plain `UIScene`, so ask first: an unrecognised selector
    // would raise an Objective-C exception and abort the app.
    unsafe {
        let responds: Bool =
            msg_send![&*scene, respondsToSelector: objc2::sel!(interfaceOrientation)];
        responds
            .as_bool()
            .then(|| msg_send![&*scene, interfaceOrientation])
    }
}

/// `-[UIViewController prefersInterfaceOrientationLocked]` of the game's view controller.
extern "C-unwind" fn prefers_hold(_controller: *mut AnyObject, _cmd: Sel) -> Bool {
    Bool::new(HOLD.get())
}

/// Asks UIKit to keep the screen turned as it is, or to let it turn again (iOS 26 and later). It is a wish: UIKit
/// holds the screen only while the game has all of it to itself. Cheap to call each frame, and nothing before the
/// window is made.
pub fn hold_orientation(on: bool) {
    if HOLD.get() == on || MainThreadMarker::new().is_none() {
        return;
    }
    let Some(window) = WINDOW.with(|w| w.borrow().clone()) else {
        return;
    };
    // SAFETY: `window` is a live `UIWindow` used on the main thread, and `rootViewController` is its getter. The
    // controller is asked first whether it has the setter, which came with iOS 26: an unrecognised selector would
    // raise an Objective-C exception and abort the app. The method is added to winit's own class, which only inherits
    // it, and the function has its signature: no arguments and a `BOOL` ("B@:"). Adding it again does nothing.
    unsafe {
        let controller: Option<Retained<AnyObject>> = msg_send![&*window, rootViewController];
        let Some(controller) = controller else {
            return;
        };
        HOLD.set(on);
        let update = objc2::sel!(setNeedsUpdateOfPrefersInterfaceOrientationLocked);
        let responds: Bool = msg_send![&*controller, respondsToSelector: update];
        if !responds.as_bool() {
            return;
        }
        let answer: extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool = prefers_hold;
        objc2::ffi::class_addMethod(
            std::ptr::from_ref(controller.class()).cast_mut(),
            objc2::sel!(prefersInterfaceOrientationLocked),
            std::mem::transmute::<extern "C-unwind" fn(*mut AnyObject, Sel) -> Bool, Imp>(answer),
            c"B@:".as_ptr(),
        );
        let _: () = msg_send![
            &*controller,
            setNeedsUpdateOfPrefersInterfaceOrientationLocked
        ];
    }
}

/// `CGPoint`, `CGSize`, `CGRect` on 64-bit iOS (`CGFloat` = `f64`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct CgPoint {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct CgSize {
    width: f64,
    height: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct CgRect {
    origin: CgPoint,
    size: CgSize,
}
// SAFETY: Matches CoreGraphics `CGPoint`, `CGSize`, `CGRect` on 64-bit iOS.
unsafe impl Encode for CgPoint {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
}
// SAFETY: Matches CoreGraphics `CGSize` on 64-bit iOS.
unsafe impl Encode for CgSize {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
}
// SAFETY: Matches CoreGraphics `CGRect` on 64-bit iOS.
unsafe impl Encode for CgRect {
    const ENCODING: Encoding = Encoding::Struct("CGRect", &[CgPoint::ENCODING, CgSize::ENCODING]);
}

/// What UIKit says of the edges of the game's view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SafeAreaInsets {
    /// Top, bottom, left and right, in points.
    pub points: [f64; 4],
    /// The view's width and height in points.
    pub size: [f64; 2],
    /// Pixels to a point.
    pub scale: f64,
}

/// UIKit's `safeAreaInsets` for the game's view, or for its window while the view has no size. `None` before the
/// window is made. A phone's may be the upright ones for a while after the window has become wide.
pub fn safe_area_insets() -> Option<SafeAreaInsets> {
    let view = VIEW.with(|v| v.borrow().clone())?;
    let window = WINDOW.with(|w| w.borrow().clone());
    // SAFETY: `view` is a live `UIView` used on the main thread, and `contentScaleFactor` is a read-only getter.
    let scale: f64 = unsafe { msg_send![&*view, contentScaleFactor] };
    let read = |view: &AnyObject| -> (UiEdgeInsets, CgRect) {
        // SAFETY: `view` is a live `UIView` (a `UIWindow` is one) used on the main thread, and `safeAreaInsets` and
        // `bounds` are read-only getters.
        unsafe { (msg_send![view, safeAreaInsets], msg_send![view, bounds]) }
    };
    let has_size =
        |(_, bounds): &(UiEdgeInsets, CgRect)| bounds.size.width > 0.0 && bounds.size.height > 0.0;
    let of_view = read(&view);
    let (insets, bounds) = match window {
        Some(window) if !has_size(&of_view) => read(&window),
        _ => of_view,
    };
    Some(SafeAreaInsets {
        points: [insets.top, insets.bottom, insets.left, insets.right],
        size: [bounds.size.width, bounds.size.height],
        scale: if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        },
    })
}

/// Where the screen of a folding iPhone folds, as UIKit's division region has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoldRegion {
    /// Left, top, width and height in the points of the game's view, with the margins UIKit keeps around the hinge.
    pub frame: [f64; 4],
    /// The screen is partly folded, and not flat.
    pub active: bool,
}

/// The fold of the display the game's view is on: `None` before iOS 27.1, on other devices and on a folding phone's
/// outer display. For up to about half a second after a turn or a close it can still be the old one.
pub fn fold() -> Option<FoldRegion> {
    // The class came with iOS 27.1, as did the method that is asked for it.
    let kinds = AnyClass::get(c"UIViewReservedRegionKind")?;
    let view = VIEW.with(|v| v.borrow().clone())?;
    // SAFETY: `view` is a live `UIView` used on the main thread. `divisionRegionKind` is a class method that returns a
    // kind, and `reservedRegionsOfKind:options:` returns an array of `UIViewReservedRegion`; option 1 includes the
    // inactive ones, so a flat screen's fold is known. The view is asked for the method first: an unrecognised
    // selector would raise an Objective-C exception and abort the app. `firstObject` is nil for an empty array, and
    // `frame` and `isActive` are read-only getters of the region.
    unsafe {
        let responds: Bool = msg_send![
            &*view,
            respondsToSelector: objc2::sel!(reservedRegionsOfKind:options:)
        ];
        if !responds.as_bool() {
            return None;
        }
        let kind: Retained<AnyObject> = msg_send![kinds, divisionRegionKind];
        let regions: Retained<AnyObject> =
            msg_send![&*view, reservedRegionsOfKind: &*kind, options: 1_usize];
        let region: Option<Retained<AnyObject>> = msg_send![&*regions, firstObject];
        let region = region?;
        let frame: CgRect = msg_send![&*region, frame];
        let active: Bool = msg_send![&*region, isActive];
        Some(FoldRegion {
            frame: [
                frame.origin.x,
                frame.origin.y,
                frame.size.width,
                frame.size.height,
            ],
            active: active.as_bool(),
        })
    }
}

/// The `UIScreen` the game's window scene is on, once one is connected. A folding iPhone has two.
pub(crate) fn screen() -> Option<Retained<AnyObject>> {
    let scene = SCENE.with(|s| s.borrow().clone())?;
    // SAFETY: `scene` is the live `UIWindowScene` UIKit connected on this thread, and `screen` is its read-only getter.
    unsafe { msg_send![&*scene, screen] }
}

/// Whether the device is a phone, and not an iPad. False off the main thread, where UIKit may not be asked.
pub fn is_phone() -> bool {
    if MainThreadMarker::new().is_none() {
        return false;
    }
    // SAFETY: this is the main thread, as checked above. `currentDevice` returns the shared `UIDevice`, and
    // `userInterfaceIdiom` is a read-only getter of an `NSInteger`; 0 is `UIUserInterfaceIdiomPhone`.
    let idiom: isize = unsafe {
        let device: Retained<AnyObject> = msg_send![objc2::class!(UIDevice), currentDevice];
        msg_send![&*device, userInterfaceIdiom]
    };
    idiom == 0
}

fn attach() {
    let scene = SCENE.with(|s| s.borrow().clone());
    let window = WINDOW.with(|w| w.borrow().clone());
    let (Some(scene), Some(window)) = (scene, window) else {
        return;
    };
    // SAFETY: `window` is a live `UIWindow` and `scene` the connected `UIWindowScene`; `setWindowScene:` moves the
    // window into the scene and `makeKeyAndVisible` shows it. Both run on the main thread, where UIKit calls the
    // scene delegate and winit runs the event loop.
    unsafe {
        let _: () = msg_send![&*window, setWindowScene: &*scene];
        let _: () = msg_send![&*window, makeKeyAndVisible];
    }
    eprintln!("game window attached to its window scene");
}
