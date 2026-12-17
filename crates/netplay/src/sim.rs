//! Deterministic virtual-clock network simulator (rollback netcode rule 51).

pub mod link;

pub use link::{LinkModel, ScheduleEntry, SimEvent, schedule_digest};
