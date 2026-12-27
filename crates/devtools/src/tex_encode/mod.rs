//! Offline deterministic GPU block texture encoders for `L3D2`.

pub mod bcn;
pub mod eac;
pub mod etc2;

pub use bcn::{encode_bc1_rgba, encode_bc3_rgba, encode_bc4_r, encode_bc5_rg};
pub use eac::{encode_eac_r11, encode_eac_rg11};
pub use etc2::{encode_etc2_rgb8, encode_etc2_rgb8a1, encode_etc2_rgba8};

/// Quality tier selector for offline block texture encoding.
///
/// Extensible for future high-effort cluster-fit / mode-search tiers without altering wire format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeQuality {
    /// Fast deterministic heuristic encoding suitable for rapid iteration and CI cooking.
    Fast,
}
