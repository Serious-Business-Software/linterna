//! Browser touch capture: canvas scaling, cancellation, and compatibility mouse suppression.

use super::{ContactId, DeviceEvent, TouchPhase};

/// Canvas sizes: the CSS box touches are reported in, and the drawable pixels they scale to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasMetrics {
    pub css: [f32; 2],
    pub drawable: [u32; 2],
}

impl CanvasMetrics {
    pub const fn new(css: [f32; 2], drawable: [u32; 2]) -> Self {
        Self { css, drawable }
    }

    /// Scales one canvas-local CSS point to drawable pixels.
    ///
    /// Returns `None` when a coordinate is non-finite or negative, or when either size is
    /// empty, so a broken report never reaches the shared state.
    pub fn drawable_px(&self, css: [f32; 2]) -> Option<[f32; 2]> {
        let usable = css.iter().all(|v| v.is_finite() && *v >= 0.)
            && self.css.iter().all(|v| v.is_finite() && *v > 0.)
            && self.drawable.iter().all(|v| *v > 0);
        if !usable {
            return None;
        }
        Some(std::array::from_fn(|i| {
            css[i] * self.drawable[i] as f32 / self.css[i]
        }))
    }
}

/// One browser touch report in canvas-local CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchReport {
    pub id: ContactId,
    pub phase: TouchPhase,
    pub css: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LiveTouch {
    id: ContactId,
    px: [f32; 2],
}

/// Browser touch capture: scales reports, tracks live contacts, and turns a lost or broken
/// touch stream into cancels. Compatibility mouse events are dropped while a touch is live
/// or carries a touch origin.
#[derive(Clone, Debug)]
pub struct TouchCapture {
    metrics: CanvasMetrics,
    live: Vec<LiveTouch>,
}

impl TouchCapture {
    pub fn new(metrics: CanvasMetrics) -> Self {
        Self {
            metrics,
            live: Vec::new(),
        }
    }

    /// Updates the canvas sizes, for example after a resize or a device pixel ratio change.
    pub fn set_metrics(&mut self, metrics: CanvasMetrics) {
        self.metrics = metrics;
    }

    /// True while `id` has not ended, cancelled, or been dropped as invalid.
    pub fn is_live(&self, id: ContactId) -> bool {
        self.live.iter().any(|touch| touch.id == id)
    }

    /// Queues the device events for one ordered batch of browser touch reports.
    ///
    /// A cancel phase cancels every live contact, because the browser gives no reliable
    /// per-contact stream once a touch sequence is lost. A move or end without usable
    /// coordinates cancels its own contact instead of leaving it stuck down.
    pub fn ingest(&mut self, reports: &[TouchReport], out: &mut Vec<DeviceEvent>) {
        for report in reports {
            if report.phase == TouchPhase::Cancel {
                self.cancel(out);
                continue;
            }
            let Some(px) = self.metrics.drawable_px(report.css) else {
                if report.phase != TouchPhase::Start {
                    self.drop_contact(report.id, out);
                }
                continue;
            };
            match report.phase {
                TouchPhase::Start => {
                    if let Some(touch) = self.live.iter_mut().find(|touch| touch.id == report.id) {
                        touch.px = px;
                    } else {
                        self.live.push(LiveTouch { id: report.id, px });
                    }
                    out.push(DeviceEvent::Touch {
                        id: report.id,
                        phase: TouchPhase::Start,
                        px,
                    });
                }
                TouchPhase::Move => {
                    if let Some(touch) = self.live.iter_mut().find(|touch| touch.id == report.id) {
                        touch.px = px;
                        out.push(DeviceEvent::Touch {
                            id: report.id,
                            phase: TouchPhase::Move,
                            px,
                        });
                    }
                }
                TouchPhase::End => {
                    if self.take(report.id).is_some() {
                        out.push(DeviceEvent::Touch {
                            id: report.id,
                            phase: TouchPhase::End,
                            px,
                        });
                    }
                }
                TouchPhase::Cancel => {}
            }
        }
    }

    /// Cancels every live contact, for example on a lost touch stream, page hide, or blur.
    pub fn cancel(&mut self, out: &mut Vec<DeviceEvent>) {
        for touch in self.live.drain(..) {
            out.push(DeviceEvent::Touch {
                id: touch.id,
                phase: TouchPhase::Cancel,
                px: touch.px,
            });
        }
    }

    /// True when a host mouse or pointer report merely duplicates touch input.
    ///
    /// `pointer_type` is the browser pointer type and `fires_touch_events` is the
    /// compatibility flag of a mouse event: either one means the report came from touch.
    /// Any mouse report while a contact is live is also dropped.
    pub fn suppress_mouse(&self, pointer_type: Option<&str>, fires_touch_events: bool) -> bool {
        pointer_type == Some("touch") || fires_touch_events || !self.live.is_empty()
    }

    fn take(&mut self, id: ContactId) -> Option<LiveTouch> {
        let index = self.live.iter().position(|touch| touch.id == id)?;
        Some(self.live.remove(index))
    }

    fn drop_contact(&mut self, id: ContactId, out: &mut Vec<DeviceEvent>) {
        if let Some(touch) = self.take(id) {
            out.push(DeviceEvent::Touch {
                id: touch.id,
                phase: TouchPhase::Cancel,
                px: touch.px,
            });
        }
    }
}
