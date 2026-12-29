//! [`FrameCost`]: what recent frames cost this device, for the drawing side of a game and nothing else.

/// What a frame has cost of late, smoothed over about a third of a second, so that a game can draw less where the
/// device is slow. A game that sets [`Game::FRAME_COST`](crate::Game::FRAME_COST) finds it in
/// [`DrawCtx::cost`](crate::progress::DrawCtx::cost).
///
/// No two devices agree on it, so it must never decide what happens in the game. Only the drawing functions see it, and
/// they cannot change the state. It is lent to them for one call. It cannot be copied, cloned or saved, so no state can
/// hold it.
pub struct FrameCost {
    frame_ms: f32,
    gpu_ms: Option<f32>,
}

impl FrameCost {
    /// For hosts and tests: what a runner measured, in nanoseconds.
    pub fn new(frame_ns: u64, gpu_ns: Option<u64>) -> FrameCost {
        let ms = |ns: u64| (ns as f64 / 1e6) as f32;
        FrameCost {
            frame_ms: ms(frame_ns),
            gpu_ms: gpu_ns.map(ms),
        }
    }

    /// The time from one drawn frame to the next, in milliseconds. It is never shorter than the screen or
    /// [`Game::drawing`](crate::Game::drawing) lets it be, however little there is to draw.
    pub fn frame_ms(&self) -> f32 {
        self.frame_ms
    }

    /// The time the graphics card worked on a frame, in milliseconds. `None` where it cannot be measured (WebGL2, any
    /// browser and some phones), and while the game draws only plain 2D, which is not measured.
    pub fn gpu_ms(&self) -> Option<f32> {
        self.gpu_ms
    }
}
