//! Reliable control messages, tag framing, binary bulk codecs, and rule 36 role table (rules 27, 27a, 36).

pub mod roles;

pub use roles::{AllowedSenders, CONTROL_ROLES, ControlError, ControlKind, SenderKind};
