//! The UIKit scene life cycle (F-155). Apps built with the iOS 27 SDK must adopt scenes or they fail to launch, and
//! winit 0.30 makes a plain `UIWindow` with no scene. The Info.plist names `LinternaSceneDelegate` as the scene
//! delegate; when UIKit connects the app's window scene, the game's window is moved into it and shown. The window may
//! be made before or after the scene connects, so whichever comes second does the attaching.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, AnyProtocol, NSObject};
use objc2::{ClassType, MainThreadOnly, Message, define_class, msg_send};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;

thread_local! {
    /// The connected window scene, once UIKit has connected it.
    static SCENE: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    /// The game's `UIWindow`, once the runner has made it.
    static WINDOW: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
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
    let window: Option<Retained<AnyObject>> = unsafe {
        let view: &AnyObject = view.cast().as_ref();
        msg_send![view, window]
    };
    WINDOW.with(|w| *w.borrow_mut() = window);
    attach();
}

/// Whether UIKit has connected a window scene (for logs and checks).
pub fn connected() -> bool {
    SCENE.with(|s| s.borrow().is_some())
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
