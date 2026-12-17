//! RN-9a: SimNet LinkModel, SimEvent, ScheduleEntry, and schedule digest (rule 51).

use netplay::PeerId;
use netplay::sim::{LinkModel, ScheduleEntry, SimEvent, schedule_digest};
use netplay::wire::MAX_DATAGRAM;

#[test]
fn link_model_defaults_and_schedule_digest_are_deterministic() {
    let model = LinkModel::default();
    assert_eq!(model.latency_ms, 0);
    assert_eq!(model.jitter_ms, 0);
    assert_eq!(model.loss_per_mille, 0);
    assert_eq!(model.duplicate_per_mille, 0);
    assert_eq!(model.reorder_per_mille, 0);
    assert_eq!(model.bandwidth_bytes_per_ms, 0);
    assert_eq!(model.mtu, MAX_DATAGRAM);

    let ev = SimEvent::LinkDown {
        from: PeerId(1),
        to: PeerId(2),
        start_us: 1000,
        end_us: 2000,
    };
    assert_eq!(ev, ev.clone());

    let entries = vec![
        ScheduleEntry {
            from: PeerId(1),
            to: PeerId(2),
            send_us: 0,
            deliver_us: 40_000,
            len: 64,
        },
        ScheduleEntry {
            from: PeerId(2),
            to: PeerId(1),
            send_us: 16_667,
            deliver_us: 56_667,
            len: 32,
        },
    ];
    let d1 = schedule_digest(&entries);
    let d2 = schedule_digest(&entries);
    assert_eq!(d1, d2);
    assert_ne!(d1, schedule_digest(&entries[..1]));
}
