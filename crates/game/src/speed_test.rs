//! What a game that measures its own drawing tells the runner: which part of it is on the screen
//! (`linterna::Play::speed_test`). The runner answers nobody, so a tick never learns a time.

/// The event that starts a section; its `id` is the section's index.
pub const SECTION: &str = "speed_test_section";
/// The event that ends the last section.
pub const DONE: &str = "speed_test_done";

impl crate::TickCtx {
    /// Starts section `index` of a speed test, ending the one before it.
    pub fn speed_section(&mut self, index: u32) {
        self.emit(SECTION, index, 0);
    }

    /// Ends the speed test's last section.
    pub fn speed_done(&mut self) {
        self.emit(DONE, 0, 0);
    }
}
