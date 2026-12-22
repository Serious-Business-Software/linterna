//! VP-31: `video_demo` plays its one clip as an intro that can be skipped, then as the loop on a television.

use linterna::game::video::VideoCmd;
use linterna::prelude::*;
use linterna::runtime::video::{VideoDirector, VideoNotice, VideoTick};
use linterna::screenshot::{RgbaImage, Screenshots};
use samples::video_demo::{VideoDemo, VideoDemoConfig};
use samples::videos::{INTRO, VIDEOS};

const VIDEOS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/videos");

/// A file of this repository, by its path from the samples crate.
fn read(path: &str) -> String {
    let path = format!("{}/{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {path}: {e}"))
}
/// The tick the intro's `Play` applies at, and how many ticks its 48 frames at 24 fps last at 60 Hz.
const START: u32 = 1;
const LENGTH: u32 = 120;

fn session() -> Session<VideoDemo> {
    Session::new(VideoDemoConfig::default(), 1, 60).unwrap()
}

fn input(buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons;
    inputs
}

/// Steps until state tick `to`, holding Start on the step that reaches `skip`; returns what the director made of
/// every tick.
fn run(
    session: &mut Session<VideoDemo>,
    director: &mut VideoDirector,
    to: u32,
    skip: Option<u32>,
) -> Vec<(u32, Vec<VideoCmd>, VideoTick)> {
    let mut seen = Vec::new();
    while session.tick_index() < to {
        let held = if skip == Some(session.tick_index() + 1) {
            buttons::START
        } else {
            0
        };
        session.step(&input(held));
        let tick = session.tick_index();
        let cmds = session
            .events()
            .iter()
            .filter_map(|e| VideoCmd::from_event(*e))
            .collect();
        seen.push((tick, cmds, director.after_tick(session.events(), tick)));
    }
    seen
}

fn ended(seen: &[(u32, Vec<VideoCmd>, VideoTick)]) -> Vec<u32> {
    seen.iter()
        .filter(|(_, _, out)| out.notices.contains(&VideoNotice::Ended { video: INTRO }))
        .map(|(tick, _, _)| *tick)
        .collect()
}

fn frames(session: &Session<VideoDemo>) -> Vec<u32> {
    let mut list = DrawList::default();
    VideoDemo::draw(session.state(), &mut list);
    list.items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::Video { video, frame, .. } => {
                assert_eq!(*video, INTRO);
                Some(*frame)
            }
            _ => None,
        })
        .collect()
}

fn director() -> VideoDirector {
    VideoDirector::new(&VIDEOS, 60)
}

fn play_loop() -> VideoCmd {
    VideoCmd::Play {
        video: INTRO,
        looping: true,
    }
}

#[test]
fn the_config_file_is_the_default() {
    let file: serde_json::Value = serde_json::from_str(include_str!("../video_demo.json")).unwrap();
    let default = serde_json::to_value(VideoDemoConfig::default()).unwrap();
    assert_eq!(file, default);
}

#[test]
fn the_intro_ends_by_itself_and_loops_on() {
    let mut session = session();
    let mut director = director();
    let seen = run(&mut session, &mut director, 400, None);
    assert_eq!(
        seen[0].1,
        [VideoCmd::Play {
            video: INTRO,
            looping: false
        }]
    );
    assert_eq!(ended(&seen), [START + LENGTH]);
    let end = &seen[(START + LENGTH - 1) as usize];
    assert_eq!(end.1, [play_loop()]);
    assert_eq!(seen[10].2.captions, ["Original test clip, no dialogue."]);
}

#[test]
fn start_skips_the_intro_without_an_end_notice() {
    let mut session = session();
    let mut director = director();
    let seen = run(&mut session, &mut director, 100, Some(30));
    assert_eq!(seen[29].1, [VideoCmd::Stop { video: INTRO }, play_loop()]);
    assert_eq!(ended(&seen), Vec::<u32>::new());
    assert_ne!(session.hash(), {
        let mut other = self::session();
        run(&mut other, &mut self::director(), 100, None);
        other.hash()
    });
}

#[test]
fn the_television_and_the_preview_show_the_same_looping_frame() {
    let mut session = session();
    let mut director = director();
    run(&mut session, &mut director, START + LENGTH + 7, None);
    let first = frames(&session);
    assert_eq!(first.len(), 2);
    assert_eq!(first[0], first[1]);
    let head = director.playhead(INTRO, session.tick_index()).unwrap();
    assert_eq!(first[0], head.frame);
    run(&mut session, &mut director, START + 2 * LENGTH + 7, None);
    assert_eq!(frames(&session), first);
    let head = director.playhead(INTRO, session.tick_index()).unwrap();
    assert_eq!(head.loops, 1);
}

fn image(session: &Session<VideoDemo>) -> RgbaImage {
    let mut shots = Screenshots::new().unwrap();
    shots.video_dir(VIDEOS_DIR);
    shots.image(session, [320, 180]).unwrap()
}

fn at(tick: u32) -> RgbaImage {
    let mut session = session();
    run(&mut session, &mut director(), tick, None);
    let hash = session.hash();
    let image = image(&session);
    assert_eq!(session.hash(), hash);
    image
}

#[test]
fn captures_and_replays_show_the_frame_of_the_tick() {
    assert_eq!(at(41).pixels, at(41).pixels);
    assert_eq!(at(41).pixels, at(42).pixels);
    assert_ne!(at(41).pixels, at(44).pixels);
    let mut session = session();
    let mut director = director();
    let first = run(&mut session, &mut director, 60, Some(30));
    let replay = session.record();
    let spec = serde_json::from_value(serde_json::json!({
        "from": 40, "to": 40, "every": 1, "size": [320, 180]
    }))
    .unwrap();
    let dir = Some(std::path::Path::new(VIDEOS_DIR));
    let clip = linterna::clip::clip_frames_in::<VideoDemo>(&replay, &spec, dir).unwrap();
    session.seek(20).unwrap();
    director.after_tick(session.events(), 20);
    for (tick, _, out) in &first[20..40] {
        session.step(&input(if *tick == 30 { buttons::START } else { 0 }));
        let again = director.after_tick(session.events(), *tick);
        assert_eq!(again.captions, out.captions);
        assert_eq!(again.notices, out.notices);
    }
    assert_eq!(image(&session).pixels, clip[0].pixels);
}

#[test]
fn the_guide_and_the_bin_say_how_to_use_video() {
    let guide = read("../../docs/GUIDE.md");
    let section = guide.split("\n## Video\n").nth(1).expect("a Video section");
    let section = section.split("\n## ").next().unwrap();
    for name in [
        "Game::videos",
        "DrawItem::Video",
        "TickCtx::video",
        "Play::video_dir",
        "Play::captions",
        "cargo xtask assets",
        "Web",
        "Windows",
    ] {
        assert!(section.contains(name), "{name}");
    }
    let bin = read("src/bin/video_demo.rs");
    assert!(bin.contains(".video_dir(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/videos\"))"));
}
