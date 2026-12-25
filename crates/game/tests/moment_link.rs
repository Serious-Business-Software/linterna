//! Moment links (ML-2): the fragment form of a run and a tick round-trips exactly, and every hostile or oversized
//! link is refused with an error, never a panic.

use fixed::StateHash;
use game::launch::LaunchContext;
use game::moment::{
    MAX_LINK_CHARS, MAX_RUN_TICKS, MomentError, MomentLink, MomentRun, MomentSource,
    check_reference,
};
use game::{Inputs, PlayerInput};

fn rng(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

fn input(buttons: u16, x: i8) -> Inputs {
    let mut i = Inputs::default();
    i.players[0] = PlayerInput {
        axis: [x, 0],
        buttons,
    };
    i
}

fn run(ticks: usize, seed: &mut u64) -> MomentRun {
    let mut inputs = Vec::new();
    let mut held = input(0, 0);
    for _ in 0..ticks {
        if rng(seed).is_multiple_of(7) {
            held = input((rng(seed) % 16) as u16, (rng(seed) % 3) as i8 - 1);
        }
        inputs.push(held);
    }
    MomentRun {
        game: "pong".into(),
        config: serde_json::json!({"p1": "human", "speed": 3}),
        seed: (rng(seed) % 1000) as u32,
        launch: None,
        inputs,
    }
}

fn link(run: MomentRun, tick: u32) -> MomentLink {
    MomentLink {
        tick,
        end: StateHash::from_hex("0123456789abcdef").unwrap(),
        source: MomentSource::Run(run),
    }
}

#[test]
fn inline_links_round_trip_exactly() {
    let mut seed = 0x9e37_79b9_7f4a_7c15;
    for ticks in [0usize, 1, 2, 60, 600, 3600] {
        let r = run(ticks, &mut seed);
        let tick = (ticks / 2) as u32;
        let original = link(r, tick);
        let text = original.to_fragment().unwrap();
        assert!(text.starts_with("moment=1&tick="), "{text}");
        assert!(text.len() <= MAX_LINK_CHARS, "{} chars", text.len());
        assert!(
            text.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"=&-_".contains(&b)),
            "{text}"
        );
        assert_eq!(MomentLink::parse(&text).unwrap(), original);
        assert_eq!(MomentLink::parse(&format!("#{text}")).unwrap(), original);
    }
}

#[test]
fn a_minute_of_input_changing_every_few_ticks_fits_in_a_link() {
    let mut seed = 7;
    let text = link(run(3600, &mut seed), 1800).to_fragment().unwrap();
    assert!(
        text.len() < MAX_LINK_CHARS / 2,
        "a minute took {} chars",
        text.len()
    );
}

#[test]
fn file_links_round_trip_and_name_only_the_reference() {
    let original = MomentLink {
        tick: 42,
        end: StateHash::from_hex("00000000ffffffff").unwrap(),
        source: MomentSource::File("pong-00000000ffffffff-600.json".into()),
    };
    let text = original.to_fragment().unwrap();
    assert_eq!(
        text,
        "moment=1&tick=42&end=00000000ffffffff&file=pong-00000000ffffffff-600.json"
    );
    assert_eq!(MomentLink::parse(&text).unwrap(), original);
}

#[test]
fn run_json_round_trips_and_reads_full_replays() {
    let mut seed = 99;
    let r = run(500, &mut seed);
    assert_eq!(MomentRun::from_json(&r.to_json()).unwrap(), r);
    let replay = game::replay::GameReplay {
        version: 1,
        game: r.game.clone(),
        config: r.config.clone(),
        seed: r.seed,
        inputs: r.inputs.clone(),
        hashes: vec!["0000000000000000".into(); 500],
        events: vec![Vec::new(); 500],
        event_positions: Default::default(),
        event_positions_3d: Default::default(),
        launch: None,
        content: None,
    };
    assert_eq!(MomentRun::from_replay(&replay), r);
    let replay_json = serde_json::to_string(&replay).unwrap();
    assert_eq!(MomentRun::from_json(&replay_json).unwrap(), r);
}

#[test]
fn a_profile_never_goes_into_a_url() {
    let mut seed = 3;
    let mut r = run(10, &mut seed);
    r.launch = Some(LaunchContext {
        profile: Some(serde_json::json!({"name": "Kat", "best": 12})),
        ..LaunchContext::default()
    });
    assert!(matches!(
        link(r.clone(), 5).to_fragment(),
        Err(MomentError::PersonalData)
    ));
    r.launch = Some(LaunchContext::default());
    let ok = link(r, 5);
    assert_eq!(MomentLink::parse(&ok.to_fragment().unwrap()).unwrap(), ok);
}

#[test]
fn oversized_runs_are_refused_on_the_way_out() {
    let mut seed = 11;
    let mut r = run(0, &mut seed);
    for _ in 0..40_000 {
        r.inputs.push(input((rng(&mut seed) % 65_535) as u16, 1));
    }
    assert!(matches!(
        link(r, 0).to_fragment(),
        Err(MomentError::TooLarge { .. })
    ));
}

fn refused(text: &str) {
    assert!(MomentLink::parse(text).is_err(), "accepted {text:?}");
}

#[test]
fn hostile_links_are_refused() {
    let mut seed = 5;
    let good = link(run(30, &mut seed), 10).to_fragment().unwrap();
    let payload = good.split("&run=").nth(1).unwrap();
    for text in [
        "",
        "#",
        "moment=2&tick=1&end=0123456789abcdef&file=a.json",
        "moment=1",
        "moment=1&tick=1&end=0123456789abcdef",
        "moment=1&tick=-1&end=0123456789abcdef&file=a.json",
        "moment=1&tick=01&end=0123456789abcdef&file=a.json",
        "moment=1&tick=4294967296&end=0123456789abcdef&file=a.json",
        "moment=1&tick=1&end=0123456789ABCDEF&file=a.json",
        "moment=1&tick=1&end=0123456789abcde&file=a.json",
        "moment=1&tick=1&end=0123456789abcdeg&file=a.json",
        "moment=1&end=0123456789abcdef&tick=1&file=a.json",
        "moment=1&tick=1&end=0123456789abcdef&file=a.json&file=b.json",
        "moment=1&tick=1&end=0123456789abcdef&file=a.json&x=1",
        "moment=1&tick=1&end=0123456789abcdef&file=",
        "moment=1&tick=1&end=0123456789abcdef&file=../secret.json",
        "moment=1&tick=1&end=0123456789abcdef&file=a/b.json",
        "moment=1&tick=1&end=0123456789abcdef&file=https:evil.json",
        "moment=1&tick=1&end=0123456789abcdef&file=A.json",
        "moment=1&tick=1&end=0123456789abcdef&file=.json",
        "moment=1&tick=1&end=0123456789abcdef&file=a.txt",
        "moment=1&tick=1&end=0123456789abcdef&run=",
        "moment=1&tick=1&end=0123456789abcdef&run=a",
        "moment=1&tick=1&end=0123456789abcdef&run=a+b/",
        "moment=1&tick=1&end=0123456789abcdef&run=AAAA",
        "moment=1&tick=1&end=0123456789abcdef&run=AAAA====",
    ] {
        refused(text);
    }
    // Truncated or corrupted DEFLATE.
    refused(&format!(
        "{}&run={}",
        good.split("&run=").next().unwrap(),
        &payload[..payload.len() / 2]
    ));
    let mut bytes = payload.as_bytes().to_vec();
    for i in (0..bytes.len()).step_by(3) {
        bytes[i] = if bytes[i] == b'A' { b'B' } else { b'A' };
    }
    let corrupt = String::from_utf8(bytes).unwrap();
    refused(&format!(
        "{}&run={corrupt}",
        good.split("&run=").next().unwrap()
    ));
    // A tick past the end of the run.
    let past = link(run(30, &mut seed), 30)
        .to_fragment()
        .unwrap()
        .replace("tick=30", "tick=31");
    assert!(matches!(
        MomentLink::parse(&past),
        Err(MomentError::PastEnd { tick: 31, last: 30 })
    ));
    // Longer than any link may be.
    let long = format!(
        "moment=1&tick=1&end=0123456789abcdef&run={}",
        "A".repeat(MAX_LINK_CHARS)
    );
    assert!(matches!(
        MomentLink::parse(&long),
        Err(MomentError::TooLarge { .. })
    ));
}

#[test]
fn a_deflate_bomb_stops_at_the_limit() {
    // Far more than MAX_RUN_BYTES of one repeated byte deflates to a few kilobytes.
    let json = format!(
        "{{\"game\":\"pong\",\"config\":\"{}\",\"seed\":0,\"inputs\":[]}}",
        "a".repeat(5 << 20)
    );
    let text = format!(
        "moment=1&tick=1&end=0123456789abcdef&run={}",
        game::moment::pack(json.as_bytes())
    );
    assert!(text.len() <= MAX_LINK_CHARS, "{} chars", text.len());
    assert!(matches!(
        MomentLink::parse(&text),
        Err(MomentError::TooLarge { .. })
    ));
}

#[test]
fn run_lengths_cannot_blow_up_memory() {
    let one = serde_json::to_string(&Inputs::default()).unwrap();
    for runs in [
        format!("[[{},{one}]]", MAX_RUN_TICKS + 1),
        format!("[[{},{one}],[{},{one}]]", MAX_RUN_TICKS, 1),
        format!("[[0,{one}]]"),
        format!("[[4294967295,{one}],[4294967295,{one}]]"),
    ] {
        let json = format!("{{\"game\":\"pong\",\"config\":null,\"seed\":0,\"inputs\":{runs}}}");
        assert!(MomentRun::from_json(&json).is_err(), "{runs}");
    }
}

#[test]
fn random_text_never_panics() {
    let mut seed = 0xdead_beef;
    let alphabet = b"moment=1&tick=end=run=file=0123456789abcdefABCDEF-_.#/+%";
    for _ in 0..20_000 {
        let len = (rng(&mut seed) % 120) as usize;
        let text: String = (0..len)
            .map(|_| alphabet[(rng(&mut seed) % alphabet.len() as u64) as usize] as char)
            .collect();
        let _ = MomentLink::parse(&text);
        let _ = MomentLink::parse(&format!("moment=1&tick=0&end=0123456789abcdef&run={text}"));
        let _ = MomentRun::from_json(&text);
    }
}

#[test]
fn references_are_plain_names() {
    for good in ["a.json", "pong-0123456789abcdef-600.json", "x_y.z.json"] {
        assert!(check_reference(good).is_ok(), "{good}");
    }
    let long = format!("{}.json", "a".repeat(200));
    for bad in [
        "",
        ".json",
        "a",
        "a.JSON",
        "../a.json",
        "a/../b.json",
        "/a.json",
        "a\\b.json",
        "http://x/a.json",
        "a b.json",
        "%2e%2e.json",
        ".hidden.json",
        long.as_str(),
    ] {
        assert!(check_reference(bad).is_err(), "{bad}");
    }
}
