//! The Rust side of the App Store bridge. StoreKit can only be called from Swift, so a generated Xcode project puts
//! a small framework, `LinternaServices`, in the app. This crate loads it, finds its class by name, as `ios_native`
//! does for Apple classes, and passes it the messages of [`store::bridge`]. The Rust build needs no Swift, and an app
//! without the framework has no App Store.
//!
//! It is one of the crates that allow `unsafe` code, because every Objective-C message sent through `objc2` is an
//! `unsafe fn`. Each `unsafe` block says why its call is sound in a `SAFETY` comment.

#![deny(unsafe_op_in_unsafe_fn)]

use store::bridge::{BridgeStore, Link};

#[cfg(any(target_os = "ios", target_os = "macos"))]
mod framework;

/// The App Store, or `None` in a program that is not an app holding the framework, and on other systems.
pub fn app_store() -> Option<BridgeStore<Box<dyn Link>>> {
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    return framework::Framework::load().map(|f| BridgeStore::new(Box::new(f) as Box<dyn Link>));
    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    None
}
