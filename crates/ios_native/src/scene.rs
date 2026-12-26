//! The UIKit scene life cycle (F-155). Apps built with the iOS 27 SDK must adopt scenes or they fail to launch, and
//! winit 0.30 makes a plain `UIWindow` with no scene. The Info.plist names `LinternaSceneDelegate` as the scene
//! delegate; when UIKit connects the app's window scene, the game's window is moved into it and shown. The window may
//! be made before or after the scene connects, so whichever comes second does the attaching.

use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, AnyProtocol, NSObject};
use objc2::{ClassType, MainThreadOnly, Message, define_class, msg_send};
use std::cell::RefCell;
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
        let responds: objc2::runtime::Bool =
            msg_send![&*scene, respondsToSelector: objc2::sel!(interfaceOrientation)];
        responds
            .as_bool()
            .then(|| msg_send![&*scene, interfaceOrientation])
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

/// Real UIKit `safeAreaInsets` in physical pixels: `[top, bottom, left, right]`.
///
/// When winit 0.30 creates a `UIWindow` via `initWithFrame:` before `LinternaSceneDelegate` attaches
/// it to a `UIWindowScene`, UIKit can keep reporting portrait `safeAreaInsets` (e.g. `top = 62pt`
/// Dynamic Island, `bottom = 34pt`, `left = 0`, `right = 0`) even after the scene and window are
/// running in landscape (`width > height`). When that mismatch is detected on a notched/Dynamic-Island
/// landscape iPhone (`top >= 40pt`, `left == 0`, `right == 0`), we map the hardware cutout to the true
/// landscape edges (`top = 0`, `left = right = notch`, `bottom = min(bottom, 21pt)`) so games fill the
/// full landscape display cleanly without a phantom top margin.
pub fn safe_area_insets() -> Option<[u32; 4]> {
    let view = VIEW.with(|v| v.borrow().clone())?;
    let window = WINDOW.with(|w| w.borrow().clone());
    let orient = interface_orientation();
    // SAFETY: `view` and `window` are live UIKit objects accessed on the main thread;
    // `safeAreaInsets`, `contentScaleFactor` and `bounds` are read-only getters.
    let (v_insets, scale, v_bounds, w_bounds, w_insets): (
        UiEdgeInsets,
        f64,
        CgRect,
        Option<CgRect>,
        Option<UiEdgeInsets>,
    ) = unsafe {
        let v_insets: UiEdgeInsets = msg_send![&*view, safeAreaInsets];
        let scale: f64 = msg_send![&*view, contentScaleFactor];
        let v_bounds: CgRect = msg_send![&*view, bounds];
        let w_bounds: Option<CgRect> = window.as_ref().map(|w| msg_send![&**w, bounds]);
        let w_insets: Option<UiEdgeInsets> =
            window.as_ref().map(|w| msg_send![&**w, safeAreaInsets]);
        (v_insets, scale, v_bounds, w_bounds, w_insets)
    };
    let (bounds, mut insets) = if v_bounds.size.width > 0.0 && v_bounds.size.height > 0.0 {
        (v_bounds, v_insets)
    } else if let (Some(wb), Some(wi)) = (w_bounds, w_insets) {
        (wb, wi)
    } else {
        (v_bounds, v_insets)
    };
    // UIInterfaceOrientationLandscapeRight = 3, UIInterfaceOrientationLandscapeLeft = 4.
    let is_landscape = matches!(orient, Some(3 | 4)) || bounds.size.width > bounds.size.height;
    if is_landscape && insets.top >= 40.0 && insets.left == 0.0 && insets.right == 0.0 {
        let notch = insets.top;
        insets = UiEdgeInsets {
            top: 0.0,
            left: notch,
            bottom: insets.bottom.min(21.0),
            right: notch,
        };
    }
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    Some([
        (insets.top.max(0.0) * s).round() as u32,
        (insets.bottom.max(0.0) * s).round() as u32,
        (insets.left.max(0.0) * s).round() as u32,
        (insets.right.max(0.0) * s).round() as u32,
    ])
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
