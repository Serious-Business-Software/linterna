//! The iOS runner's calls into Apple frameworks: game controllers and hardware keyboards (GameController), the
//! audio session (AVAudioSession), the motion sensors (Core Motion), the window scene and haptics (UIKit), and the time zone (Foundation). This is the
//! only crate in the workspace that allows `unsafe` code, because every Objective-C message sent through the `objc2`
//! framework crates is an `unsafe fn`. Each `unsafe` block says why its call is sound in a `SAFETY` comment, and the
//! crate is empty on every target but iOS.
//!
//! Everything here runs on the main thread, where winit runs the event loop and these frameworks expect to be used.

#![cfg(target_os = "ios")]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod audio_session;
pub mod clock;
pub mod haptics;
pub mod keyboard;
pub mod motion;
pub mod pads;
pub mod scene;
