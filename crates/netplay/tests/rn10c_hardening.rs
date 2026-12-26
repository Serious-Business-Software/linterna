//! RN-10c-1: bounded JSON control decoding and HistoryChunk RLE expansion bound.

use game::{Inputs, NetInputs, PlayerInput};
use netplay::control::{
    ControlError, ControlKind, ControlMessage, MAX_HISTORY_CHUNK_TICKS, MAX_INPUT_REPLY_TICKS,
    MAX_RECORD_DIGEST_BLOCKS, decode_control, encode_control,
};

#[test]
fn hostile_json_control_vectors_are_bounded_during_deserialization() {
    // Construct a ~4 MiB hostile InputReply with ~1.2M empty `{}` SlotInputs.
    // Without deserialization-time bounding, this would allocate ~100+ MiB of SlotInputs
    // before validate_control runs.
    let mut hostile = Vec::with_capacity(4 * 1024 * 1024);
    hostile.push(ControlKind::InputReply as u8);
    hostile.extend_from_slice(br#"{"InputReply":{"slot":0,"first_tick":0,"inputs":["#);
    for i in 0..1_200_000usize {
        if i > 0 {
            hostile.push(b',');
        }
        hostile.extend_from_slice(b"{}");
    }
    hostile.extend_from_slice(b"]}}");
    assert!(
        hostile.len() > 3 * 1024 * 1024,
        "hostile payload must be multi-megabyte"
    );

    let err = decode_control(&hostile).unwrap_err();
    assert!(
        matches!(
            err,
            ControlError::Invalid(_) | ControlError::TooLarge { .. }
        ),
        "expected bounded refusal for hostile InputReply, got {err:?}"
    );

    // Just over MAX_INPUT_REPLY_TICKS (small JSON, ~15 KiB) must also be rejected during decode.
    let mut over_cap = vec![ControlKind::InputReply as u8];
    over_cap.extend_from_slice(br#"{"InputReply":{"slot":0,"first_tick":0,"inputs":["#);
    for i in 0..=MAX_INPUT_REPLY_TICKS {
        if i > 0 {
            over_cap.push(b',');
        }
        over_cap.extend_from_slice(b"{}");
    }
    over_cap.extend_from_slice(b"]}}");
    assert!(
        matches!(decode_control(&over_cap), Err(ControlError::Invalid(_))),
        "InputReply with MAX_INPUT_REPLY_TICKS + 1 items must fail with Invalid"
    );

    // Just over MAX_RECORD_DIGEST_BLOCKS must fail during decode.
    let mut over_digest = vec![ControlKind::RecordDigest as u8];
    over_digest.extend_from_slice(br#"{"RecordDigest":{"blocks":["#);
    for i in 0..=MAX_RECORD_DIGEST_BLOCKS {
        if i > 0 {
            over_digest.push(b',');
        }
        over_digest.extend_from_slice(b"[0,0]");
    }
    over_digest.extend_from_slice(b"]}}");
    assert!(
        matches!(
            decode_control(&over_digest),
            Err(ControlError::Invalid(_) | ControlError::TooLarge { .. })
        ),
        "RecordDigest over cap must be refused"
    );

    // Ready.rtt_ms, DropQuery.peers, DropReply.held, DropAt.ticks over 4 entries must fail during decode.
    for (tag, body) in [
        (
            ControlKind::Ready,
            r#"{"Ready":{"fingerprint":"0000000000000000","rtt_ms":[[1,1],[2,1],[3,1],[4,1],[5,1]]}}"#,
        ),
        (
            ControlKind::DropQuery,
            r#"{"DropQuery":{"epoch":0,"query":1,"peers":[1,2,3,4,5]}}"#,
        ),
        (
            ControlKind::DropReply,
            r#"{"DropReply":{"epoch":0,"query":1,"held":[[0,null],[1,null],[2,null],[3,null],[0,null]]}}"#,
        ),
        (
            ControlKind::DropAt,
            r#"{"DropAt":{"epoch":0,"slots":15,"ticks":[[0,1],[1,1],[2,1],[3,1],[0,2]]}}"#,
        ),
    ] {
        let mut raw = vec![tag as u8];
        raw.extend_from_slice(body.as_bytes());
        assert!(
            matches!(decode_control(&raw), Err(ControlError::Invalid(_))),
            "{tag:?} over-cap vec must fail with Invalid"
        );
    }

    // Valid MAX_INPUT_REPLY_TICKS InputReply still round-trips.
    let ok_reply = ControlMessage::InputReply {
        slot: 0,
        first_tick: 0,
        inputs: vec![netplay::SlotInput::default(); MAX_INPUT_REPLY_TICKS],
    };
    let encoded = encode_control(&ok_reply).expect("at-cap InputReply encodes");
    assert_eq!(
        decode_control(&encoded).expect("at-cap InputReply decodes"),
        ok_reply
    );
}

#[test]
fn history_chunk_rle_expansion_is_bounded() {
    // Rule 26: a small ~1.3 KB RLE HistoryChunk must never expand into 65,536 Inputs.
    const { assert!(MAX_HISTORY_CHUNK_TICKS <= 4096) };

    // Build a crafted RLE HistoryChunk claiming 257 entries x 255 repeats = 65,535 ticks (~1.3 KB).
    let mut bomb = vec![ControlKind::HistoryChunk as u8];
    bomb.extend_from_slice(&0u32.to_le_bytes()); // first_tick = 0
    let entries: u32 = 257;
    bomb.extend_from_slice(&entries.to_le_bytes());
    for _ in 0..entries {
        bomb.push(255); // repeat count
        bomb.push(0); // present = 0
        bomb.push(0); // ui_player = 0
        bomb.push(0); // mouse = None
        bomb.push(0); // ui = None
    }
    bomb.extend_from_slice(&0u32.to_le_bytes()); // checksum count = 0
    assert!(bomb.len() < 1500, "crafted RLE bomb is under 1.5 KB");
    assert!(
        decode_control(&bomb).is_err(),
        "1.3 KB RLE bomb expanding to 65,535 Inputs must be refused"
    );

    // A valid chunk at MAX_HISTORY_CHUNK_TICKS still round-trips.
    let idle = Inputs {
        players: [PlayerInput::default(); 4],
        mouse: None,
        aim: [None; 4],
        ui: None,
        net: Some(NetInputs {
            present: 0b0011,
            ui_player: 0,
            pointers: [None; 4],
        }),
        signal: None,
        motion: None,
        fingers: [None; 5],
        face: None,
        crank: None,
    };
    let ok = ControlMessage::HistoryChunk {
        first_tick: 0,
        inputs: vec![idle; MAX_HISTORY_CHUNK_TICKS],
        checksums: Vec::new(),
    };
    let encoded = encode_control(&ok).expect("at-cap HistoryChunk encodes");
    assert_eq!(
        decode_control(&encoded).expect("at-cap HistoryChunk decodes"),
        ok
    );
}
