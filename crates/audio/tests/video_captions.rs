//! `Captions::set_video`: the video caption block after the sound captions, dedupe within each kind, the shared
//! cap and the non-decaying sentinel.

use audio::AudioConfig;
use audio::captions::{CAPTION_NS, Captions, MAX_CAPTIONS, Side};
use game::{Fx, TickCtx, WorldPos};

fn world(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

const CONFIG: &str = r#"{
    "sounds": {"step": "step.wav", "door": "door.wav"},
    "events": {
        "step": {"sound": "step", "caption": "footsteps", "falloff": {"inner": 4, "outer": 16}},
        "door": {"sound": "door", "caption": "door creaks", "pan_by_id": {"2": 12}}
    }
}"#;

fn captions() -> Captions {
    Captions::new(&AudioConfig::from_json(CONFIG).unwrap())
}

fn lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_string()).collect()
}

/// Heard sound captions at the listener with no pan.
fn hear(c: &mut Captions, kinds: &[(&'static str, u32)]) {
    let mut ctx = TickCtx::new(0, 0);
    for (kind, id) in kinds {
        ctx.emit(kind, *id, 0);
    }
    c.hear(ctx.events(), ctx.event_positions(), world(0, 0), 16.0);
}

#[test]
fn video_lines_follow_the_sound_block_in_cue_order() {
    let mut c = captions();
    c.set_video(&lines(&["one", "two"]));
    assert_eq!(c.lines(), ["one", "two"]);
    for caption in c.shown() {
        assert_eq!(caption.side, None);
        assert_eq!(caption.left_ns, u64::MAX, "video lines carry the sentinel");
    }
    hear(&mut c, &[("door", 3)]);
    assert_eq!(
        c.lines(),
        ["door creaks", "one", "two"],
        "a sound caption inserts before the video block"
    );
    hear(&mut c, &[("door", 2)]);
    assert_eq!(
        c.lines(),
        ["door creaks >", "one", "two"],
        "sounds stay before the video lines and the shared cap trims the oldest sound"
    );
    c.set_video(&lines(&["three"]));
    assert_eq!(
        c.lines(),
        ["door creaks >", "three"],
        "a new video block replaces the old one after the sounds"
    );
    assert_eq!(c.shown()[0].side, Some(Side::Right));
    assert_eq!(c.shown()[1].side, None);
}

#[test]
fn dedupe_is_within_each_kind() {
    let mut c = captions();
    c.set_video(&lines(&["alpha", "beta", "alpha", "", "beta"]));
    assert_eq!(
        c.lines(),
        ["alpha", "beta"],
        "video repeats drop once, empties go"
    );
    c.set_video(&lines(&["alpha"]));
    hear(&mut c, &[("door", 3)]);
    assert_eq!(c.lines(), ["door creaks", "alpha"]);
    hear(&mut c, &[("door", 3)]);
    assert_eq!(
        c.lines(),
        ["door creaks", "alpha"],
        "a repeated sound caption dedupes without touching the video line"
    );
    let mut c = captions();
    c.set_video(&lines(&["door creaks"]));
    hear(&mut c, &[("door", 3)]);
    assert_eq!(
        c.lines(),
        ["door creaks", "door creaks"],
        "the same text in each kind shows twice"
    );
    assert_eq!(c.shown()[0].left_ns, CAPTION_NS);
    assert_eq!(c.shown()[1].left_ns, u64::MAX);
}

#[test]
fn the_shared_cap_drops_the_oldest_sound_then_the_oldest_video() {
    assert_eq!(MAX_CAPTIONS, 3);
    let mut c = captions();
    c.set_video(&lines(&["v1", "v2"]));
    hear(&mut c, &[("door", 3)]);
    hear(&mut c, &[("door", 2)]);
    assert_eq!(
        c.lines(),
        ["door creaks >", "v1", "v2"],
        "two sounds and two video lines keep three, the oldest sound gone"
    );
    let mut c = captions();
    c.set_video(&lines(&["a", "b", "c", "d"]));
    assert_eq!(
        c.lines(),
        ["b", "c", "d"],
        "four video lines drop the oldest video line"
    );
    let mut c = captions();
    c.set_video(&lines(&["a", "b", "c"]));
    hear(&mut c, &[("door", 3)]);
    assert_eq!(
        c.lines(),
        ["a", "b", "c"],
        "a sound arriving at a full video block is the oldest sound and goes"
    );
    let mut c = captions();
    hear(&mut c, &[("door", 3), ("door", 2)]);
    c.set_video(&lines(&["a", "b", "c"]));
    assert_eq!(
        c.lines(),
        ["a", "b", "c"],
        "a video block displaces the sound captions first"
    );
}

#[test]
fn the_video_sentinel_does_not_decay_while_sounds_do() {
    let mut c = captions();
    c.set_video(&lines(&["still here"]));
    hear(&mut c, &[("door", 3)]);
    c.advance(CAPTION_NS);
    assert_eq!(
        c.lines(),
        ["still here"],
        "the sound expired, the video line did not"
    );
    assert_eq!(
        c.shown()[0].left_ns,
        u64::MAX,
        "the sentinel is kept exactly"
    );
    c.advance(u64::MAX / 2);
    assert_eq!(c.lines(), ["still here"]);
    assert_eq!(c.shown()[0].left_ns, u64::MAX);
}

#[test]
fn an_empty_video_block_clears_only_the_video_lines() {
    let mut c = captions();
    c.set_video(&lines(&["v1", "v2"]));
    hear(&mut c, &[("door", 3)]);
    assert_eq!(c.lines(), ["door creaks", "v1", "v2"]);
    c.set_video(&[]);
    assert_eq!(
        c.lines(),
        ["door creaks"],
        "an empty video block clears video only"
    );
    assert_eq!(c.shown()[0].left_ns, CAPTION_NS);
    c.set_video(&lines(&["v3"]));
    c.clear();
    assert!(c.shown().is_empty(), "clear removes both kinds");
}
