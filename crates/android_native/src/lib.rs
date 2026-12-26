//! The Android runner's bridge to the Android NDK and JVM (`GameActivity`, JNI, logcat, system insets,
//! audio focus, haptics, gamepads, motion sensors, heat and battery saver, the screen's refresh rate, services written in Kotlin,
//! and device time zone).
//!
//! Alongside `ios_native`, this is one of the two crates in the workspace allowed to contain `unsafe` code,
//! strictly guarded by `#![deny(unsafe_op_in_unsafe_fn)]` and documented with `SAFETY` comments. The crate
//! compiles to nothing on every non-Android target.

#![cfg(target_os = "android")]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod app;
pub mod assets;
pub mod audio_session;
pub mod clock;
pub mod haptics;
pub mod insets;
pub mod motion;
pub mod pads;
pub mod power;
pub mod screen;
pub mod services;

pub use winit::platform::android::activity::AndroidApp;
