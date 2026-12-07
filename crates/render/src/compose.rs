//! What drawing a frame reports. The GPU composer that fills it in lands in R-2.

use crate::plan::PlanWarning;

/// What drawing one frame reported: whether it took the legacy path (Fixed rule 2), the plan's warnings, and the
/// shaders drawn with their fallback.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameReport {
    pub legacy_path: bool,
    pub warnings: Vec<PlanWarning>,
    pub fallbacks: Vec<String>,
}
