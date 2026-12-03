use super::{ContactId, TouchPhase};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestureSample {
    pub tap: bool,
    pub drag: [i8; 2],
    pub pinch: i8,
}

/// The contact tracking seam used by the gate's fixture recognizer.
pub trait GestureRecognizer {
    fn reset(&mut self, viewport: [u32; 2]);
    fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]);
    fn sample(&mut self) -> GestureSample;
}

struct InertGestures;

impl GestureRecognizer for InertGestures {
    fn reset(&mut self, _viewport: [u32; 2]) {}
    fn contact(&mut self, _id: ContactId, _phase: TouchPhase, _px: [f32; 2]) {}
    fn sample(&mut self) -> GestureSample {
        GestureSample::default()
    }
}

/// Shared recognizer. Reset cancels all contacts and updates the projection.
pub struct Gestures {
    recognizer: Box<dyn GestureRecognizer>,
}

impl Gestures {
    /// The gate starts with inert gestures. The touch lane supplies the live implementation.
    pub fn new(viewport: [u32; 2]) -> Self {
        Self::with_recognizer(viewport, InertGestures)
    }

    pub fn with_recognizer(
        viewport: [u32; 2],
        mut recognizer: impl GestureRecognizer + 'static,
    ) -> Self {
        recognizer.reset(viewport);
        Self {
            recognizer: Box::new(recognizer),
        }
    }

    pub fn reset(&mut self, viewport: [u32; 2]) {
        self.recognizer.reset(viewport);
    }

    pub fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) {
        self.recognizer.contact(id, phase, px);
    }

    pub fn sample(&mut self) -> GestureSample {
        self.recognizer.sample()
    }
}
