//! System window insets reported by Android's `WindowInsetsCompat` (display cutout + system bars), in physical pixels.

use std::sync::Mutex;

static INSETS: Mutex<[u32; 4]> = Mutex::new([0; 4]);

/// Updates the cached `[top, bottom, left, right]` insets in physical pixels.
pub fn set(top: u32, bottom: u32, left: u32, right: u32) {
    if let Ok(mut guard) = INSETS.lock() {
        *guard = [top, bottom, left, right];
    }
}

/// Returns the latest `[top, bottom, left, right]` insets in physical pixels.
pub fn current() -> [u32; 4] {
    INSETS.lock().map(|guard| *guard).unwrap_or([0; 4])
}
