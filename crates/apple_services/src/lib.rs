//! The Rust side of the App Store and Game Center bridges. StoreKit can only be called from Swift, so a generated
//! Xcode project puts a small framework, `LinternaServices`, in the app, with one class for each service the game asks
//! for. This crate loads it, finds a class by name, as `ios_native` does for Apple classes, and passes it the messages
//! of `store::bridge` or `social::bridge`. The Rust build needs no Swift, and an app without the framework, or whose
//! framework lacks a class, does not have that service.
//!
//! It is one of the crates that allow `unsafe` code, because every Objective-C message sent through `objc2` is an
//! `unsafe fn`. Each `unsafe` block says why its call is sound in a `SAFETY` comment.

#![deny(unsafe_op_in_unsafe_fn)]

use services::Link;
use std::ffi::CStr;

#[cfg(any(target_os = "ios", target_os = "macos"))]
mod framework;

/// The App Store, or `None` in a program that is not an app holding its class, and on other systems.
#[cfg(feature = "store")]
pub fn app_store() -> Option<store::bridge::BridgeStore<Box<dyn Link>>> {
    link(c"LinternaServices", "app-store").map(store::bridge::BridgeStore::new)
}

/// Game Center, or `None` in a program that is not an app holding its class, and on other systems.
#[cfg(feature = "social")]
pub fn game_center() -> Option<social::bridge::BridgeSocial<Box<dyn Link>>> {
    link(c"LinternaGameCenter", "game-center").map(social::bridge::BridgeSocial::new)
}

/// The framework's `class`, started, under the `name` the developer's log knows it by.
fn link(class: &'static CStr, name: &'static str) -> Option<Box<dyn Link>> {
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    return framework::Framework::load(class, name).map(|f| Box::new(f) as Box<dyn Link>);
    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    {
        let _ = (class, name);
        None
    }
}
