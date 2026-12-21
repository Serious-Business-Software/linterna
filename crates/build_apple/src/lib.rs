//! The Apple builders. [`Ios`] makes an `.ipa` for the App Store from the Xcode project in `ios/<Name>/`. [`Mac`] makes
//! a `.pkg` for the Mac App Store from the one in `mac/<Name>/`, or a zip for a direct download when the game sets
//! `mac_distribution = "direct"` under `[package.metadata.linterna]`.
//!
//! Xcode signs, with the team in the project's untracked `Config/Local.xcconfig` and the Apple account signed in to
//! Xcode; no certificate or password passes through here. A release stops at the exported files and uploads nothing.
//! Entitlements and a StoreKit configuration, when a game sells anything, belong in these projects' generators.
#![forbid(unsafe_code)]

mod ios;
mod mac;
mod mac_xcode;
mod xcode;

pub use ios::Ios;
pub use mac::Mac;
pub use xcode::Tools;
