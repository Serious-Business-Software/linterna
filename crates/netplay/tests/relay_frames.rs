//! OP-1: lobby and relay frames, join codes and relay framing (`docs/netplay-protocol.md`, rules 29 to 31, 36).

use netplay::PeerId;
use netplay::lobby::frames::{
    CODE_ALPHABET, CODE_LEN, ClientFrame, MAX_RELAY_FRAME, MAX_TEXT_FRAME, ServerFrame,
    check_hello, code_from_random, decode_relay, encode_relay, member_ok, name_ok, normalize_code,
    parse_client, parse_server, to_text,
};
use netplay::peer::{LinkCaps, RoomMember};

fn protocol_json_blocks() -> Vec<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/netplay-protocol.md"
    );
    let doc = std::fs::read_to_string(path).expect("read docs/netplay-protocol.md");
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    let mut marked = false;
    for line in doc.lines() {
        match (&mut current, line.trim()) {
            (None, "<!-- frame -->") => marked = true,
            (None, "```json") if marked => current = Some(String::new()),
            (Some(block), "```") => {
                blocks.push(std::mem::take(block));
                current = None;
            }
            (Some(block), _) => {
                block.push_str(line);
                block.push('\n');
            }
            (None, _) => marked = false,
        }
    }
    blocks
}

#[test]
fn every_json_block_in_the_protocol_document_is_a_frame() {
    let blocks = protocol_json_blocks();
    assert!(
        blocks.len() >= 7,
        "expected the documented frames, found {}",
        blocks.len()
    );
    for block in blocks {
        let client = parse_client(&block);
        let server = parse_server(&block);
        assert!(client.is_ok() || server.is_ok(), "not a frame: {block}");
    }
}

#[test]
fn frames_round_trip_and_match_ids_are_decimal_strings() {
    let members = vec![RoomMember {
        peer: PeerId(1),
        name: "Ada".into(),
        slots: 1,
        links: LinkCaps::RELAY_ONLY,
    }];
    let starting = ServerFrame::Starting {
        match_id: u64::MAX,
        members: members.clone(),
    };
    let text = to_text(&starting);
    assert!(
        text.contains("\"match_id\":\"18446744073709551615\""),
        "{text}"
    );
    assert_eq!(parse_server(&text).unwrap(), starting);
    let joined = ServerFrame::Joined {
        me: PeerId(1),
        host: PeerId(1),
        code: "K7MQ2X".into(),
        members,
        match_id: None,
    };
    let text = to_text(&joined);
    assert!(text.contains("\"match_id\":null"), "{text}");
    assert_eq!(parse_server(&text).unwrap(), joined);
    let start = ClientFrame::Start { match_id: 7 };
    assert_eq!(to_text(&start), r#"{"type":"start","match_id":"7"}"#);
    assert_eq!(parse_client(&to_text(&start)).unwrap(), start);
}

#[test]
fn malformed_frames_are_refused() {
    for bad in [
        r#"{"type":"start","match_id":7}"#,
        r#"{"type":"start","match_id":"-7"}"#,
        r#"{"type":"start","match_id":"18446744073709551616"}"#,
        r#"{"type":"start","match_id":""}"#,
        r#"{"type":"start","match_id":"1","extra":true}"#,
        r#"{"type":"signal","to":2}"#,
        r#"{"type":"hello","protocol":1,"game":"pong","name":"A","slots":300,"max_slots":2,"links":0}"#,
        r#"{"type":"hello","protocol":1,"game":"pong","name":"A","slots":1,"links":0}"#,
        r#"{"type":"start","match_id":"07"}"#,
        r#"{"type":"start","match_id":"000000000000000000001"}"#,
        "not json",
        "",
    ] {
        assert!(parse_client(bad).is_err(), "accepted {bad}");
    }
    let long = format!(
        r#"{{"type":"error","reason":"{}","fatal":true}}"#,
        "x".repeat(MAX_TEXT_FRAME)
    );
    assert!(parse_server(&long).is_err());
}

#[test]
fn hello_limits() {
    assert_eq!(check_hello(1, "pong", "Ada", (1, 4)), Ok(()));
    assert_eq!(check_hello(1, "my-game_2", &"n".repeat(24), (4, 4)), Ok(()));
    assert_eq!(check_hello(2, "pong", "Ada", (1, 4)), Err("protocol"));
    assert_eq!(
        check_hello(1, "pong", "Ada", (0, 4)),
        Err("spectators_unsupported")
    );
    assert_eq!(check_hello(1, "pong", "Ada", (5, 4)), Err("bad_hello"));
    assert_eq!(check_hello(1, "pong", "Ada", (2, 1)), Err("bad_hello"));
    assert_eq!(check_hello(1, "pong", "Ada", (1, 5)), Err("bad_hello"));
    assert_eq!(check_hello(1, "pong", "A\nB", (1, 2)), Err("bad_hello"));
    assert_eq!(check_hello(1, "Pong", "Ada", (1, 4)), Err("bad_hello"));
    assert_eq!(check_hello(1, "", "Ada", (1, 4)), Err("bad_hello"));
    assert_eq!(
        check_hello(1, &"g".repeat(33), "Ada", (1, 4)),
        Err("bad_hello")
    );
    assert_eq!(check_hello(1, "pong", "", (1, 4)), Err("bad_hello"));
    assert_eq!(
        check_hello(1, "pong", &"\u{e9}".repeat(25), (1, 4)),
        Err("bad_hello")
    );
}

#[test]
fn relay_framing_bounds() {
    let max = vec![7u8; MAX_RELAY_FRAME - 2];
    let frame = encode_relay(0xFFFE, &max).unwrap();
    assert_eq!(frame.len(), MAX_RELAY_FRAME);
    assert_eq!(&frame[..2], &[0xFE, 0xFF]);
    let (addr, body) = decode_relay(&frame).unwrap();
    assert_eq!((addr, body), (0xFFFE, &max[..]));
    assert!(matches!(
        encode_relay(1, &[]),
        Err(netplay::wire::WireError::Truncated { .. })
    ));
    assert!(encode_relay(1, &vec![0; MAX_RELAY_FRAME - 1]).is_err());
    assert!(decode_relay(&[1, 0]).is_err());
    assert!(decode_relay(&vec![0; MAX_RELAY_FRAME + 1]).is_err());
    assert_eq!(decode_relay(&[2, 0, 9]).unwrap(), (2, &[9u8][..]));
}

#[test]
fn join_codes() {
    assert_eq!(normalize_code("k7mq-2x").as_deref(), Some("K7MQ2X"));
    assert_eq!(normalize_code(" K7 MQ 2X ").as_deref(), Some("K7MQ2X"));
    for bad in [
        "K7MQ2",
        "K7MQ2XY",
        "K7MQ0X",
        "K7MQIX",
        "K7MQLX",
        "K7MQOX",
        "K7MQ1X",
        "K7MQ\u{e9}X",
    ] {
        assert_eq!(normalize_code(bad), None, "{bad}");
    }
    for seed in [0u64, 1, 31, u64::MAX, 0x1234_5678_9abc_def0] {
        let code = code_from_random(seed);
        assert_eq!(code.len(), CODE_LEN);
        assert!(code.bytes().all(|b| CODE_ALPHABET.contains(&b)));
        assert_eq!(normalize_code(&code), Some(code.clone()));
    }
    assert_ne!(code_from_random(1), code_from_random(2));
}

#[test]
fn announced_members_are_checked() {
    let member = |peer: u16, name: &str, slots: u8| RoomMember {
        peer: PeerId(peer),
        name: name.into(),
        slots,
        links: LinkCaps::RELAY_ONLY,
    };
    assert!(member_ok(&member(1, "Ada", 1)));
    assert!(member_ok(&member(0xFFFC, "Ada", 4)));
    assert!(!member_ok(&member(0, "Ada", 1)));
    assert!(!member_ok(&member(0xFFFE, "Ada", 1)));
    assert!(!member_ok(&member(2, "Ada", 0)));
    assert!(!member_ok(&member(2, "Ada", 5)));
    assert!(!member_ok(&member(2, "", 1)));
    assert!(!member_ok(&member(2, "a\u{7}b", 1)));
    assert!(!name_ok("a\u{85}b"), "U+0085 is category Cc");
    assert!(name_ok("a\u{a0}b"), "U+00A0 is not");
    assert!(name_ok(&"\u{e9}".repeat(24)));
    assert!(!name_ok(&"x".repeat(25)));
}
