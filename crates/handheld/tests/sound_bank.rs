//! A game's `audio.json` on a device: what it reads, what each event does, and a runner that plays it.

use game::one_bit::OneBit;
use game::{ConfigError, Game, Inputs, Screen, StateHasher, TickCtx, buttons};
use handheld::pretend::Pretend;
use handheld::sound::{Bank, Mixer, RATE, Tap};
use handheld::{Runner, keys};

/// A WAV file with one chunk before its samples that nobody asked for, as many tools write.
fn wav(format: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> &'static [u8] {
    let mut file = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
    let block = channels * bits / 8;
    file.extend(format.to_le_bytes());
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(block)).to_le_bytes());
    file.extend(block.to_le_bytes());
    file.extend(bits.to_le_bytes());
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file.leak()
}

fn blip() -> &'static [u8] {
    wav(1, 1, 11_025, 8, &[128, 255, 0])
}

/// A stereo sound of the device's own rate that says `level` on the left for `length` samples.
fn steady(level: i16, length: usize) -> &'static [u8] {
    let sample = [level.to_le_bytes(), [0; 2]].concat();
    wav(1, 2, RATE, 16, &sample.repeat(length))
}

fn next(mixer: &mut Mixer) -> i16 {
    let mut out = [[0; 2]];
    mixer.mix(&mut out);
    out[0][0]
}

fn refused(json: &str) -> String {
    Bank::new(json, &[("a.wav", blip())]).unwrap_err()
}

#[test]
fn what_is_left_out_is_listed() {
    let json = r#"{
        "volumes": {"master": 0.7, "music": 1, "sfx": 0.0000001},
        "sounds": {"blip": "a.wav", "song": "b.ogg"},
        "music": {"sound": "song", "volume": 0.5},
        "events": {
            "hop": {"sound": "blip", "volume": 0.25, "caption": "hop", "announce": "polite"},
            "far": {"sound": "blip", "falloff": {"inner": 1, "outer": 2}},
            "side": {"sound": "blip", "bus": "music", "pan_by_id": {"3": -1.5}, "looping": true, "stop_on": ["hop"]}
        },
        "music_events": {"night": {"sound": "song", "fade": 1.5}, "day": {"sound": "blip", "fade": 0.0}},
        "stop_events": {"hush": {"bus": "sfx", "fade": 0.25}, "end": {"sound": "song"}},
        "stream": {"longer_than": 3}
    }"#;
    let bank = Bank::new(json, &[("b.ogg", b"OggS"), ("a.wav", blip())]).unwrap();
    assert_eq!(bank.bytes(), 3);
    let start = |line: &String| line.split(" is ").next().unwrap().to_string();
    let lacks: Vec<_> = bank.lacks().iter().map(start).collect();
    let want = [
        "song: Ogg Vorbis",
        "far: falloff",
        "side: pan_by_id",
        "night: a fade",
        "hush: a fade",
    ];
    assert_eq!(lacks, want);
    assert!(Bank::new("{}", &[]).unwrap().lacks().is_empty());
}

#[test]
fn a_mistake_is_an_error_as_on_a_computer() {
    let sounds = r#""sounds": {"blip": "a.wav"}"#;
    assert!(refused(r#"{"sounds": {"blip": "c.wav"}}"#).contains("no file c.wav"));
    assert!(refused(r#"{"music": {"sound": "tune"}}"#).contains("unknown sound"));
    assert!(refused(r#"{"loudness": 1}"#).contains("loudness"));
    for volume in ["1.01", "-0.1", "2", "1e300", "-1e-300"] {
        let json = format!(
            r#"{{{sounds}, "events": {{"hop": {{"sound": "blip", "volume": {volume}}}}}}}"#
        );
        assert!(refused(&json).contains("hop: volume"), "{volume}");
    }
    let both =
        format!(r#"{{{sounds}, "stop_events": {{"end": {{"sound": "blip", "bus": "sfx"}}}}}}"#);
    assert!(refused(&both).contains("one of sound and bus"));
    let broken = Bank::new(&format!("{{{sounds}}}"), &[("a.wav", b"hello")]);
    assert_eq!(broken.unwrap_err(), "blip: not a WAV file");
}

const GAME: &str = r#"{
    "volumes": {"master": 0.5},
    "sounds": {"one": "1", "ten": "10", "hundred": "100", "thousand": "1000"},
    "music": {"sound": "thousand"},
    "events": {
        "hop": {"sound": "one"},
        "hum": {"sound": "ten", "looping": true, "volume": 0.5, "stop_on": ["hop"]},
        "swap": {"sound": "one", "volume": 0}
    },
    "music_events": {"swap": {"sound": "hundred", "volume": 0.25}},
    "stop_events": {"hush": {"bus": "master"}, "rest": {"sound": "thousand"}}
}"#;

fn game_bank() -> Bank {
    let files = [
        ("1", steady(16, 3)),
        ("10", steady(160, 3)),
        ("100", steady(1_600, 3)),
        ("1000", steady(16_000, 3)),
    ];
    Bank::new(GAME, &files).unwrap()
}

#[test]
fn each_event_does_what_the_file_says() {
    let bank = game_bank();
    let mut mixer = bank.mixer();
    assert_eq!(
        next(&mut mixer),
        8_000,
        "the music starts by itself, at the master volume"
    );
    bank.hear("nothing", &mut mixer);
    bank.hear("hum", &mut mixer);
    bank.hear("hum", &mut mixer);
    assert_eq!(
        (next(&mut mixer), mixer.playing()),
        (8_040, 2),
        "a loop is started over"
    );
    bank.hear("hop", &mut mixer);
    bank.hear("hop", &mut mixer);
    assert_eq!(
        (next(&mut mixer), mixer.playing()),
        (8_016, 3),
        "the hum stops, hops add up"
    );
    bank.hear("swap", &mut mixer);
    assert_eq!(next(&mut mixer), 200 + 16);
    bank.hear("rest", &mut mixer);
    assert_eq!(
        next(&mut mixer),
        200 + 16,
        "another music than the one it names"
    );
    bank.hear("hush", &mut mixer);
    assert_eq!((next(&mut mixer), mixer.playing()), (0, 0));
}

/// Hops while A is pressed.
struct Hopper;

impl Game for Hopper {
    type Config = ();
    type State = ();
    const NAME: &'static str = "hopper";
    const TICK_RATE: u32 = 50;
    const SCREEN: Screen = Screen {
        size: [32, 8],
        ..Screen::LANDSCAPE
    };
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), inputs: &Inputs, ctx: &mut TickCtx) {
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            ctx.emit("hop", 0, 0);
        }
    }
    fn hash(_: &(), _: &mut StateHasher) {}
}

fn heard(tap: &mut Tap, count: usize) -> Vec<i16> {
    let (mut left, mut right) = (vec![0; count], vec![0; count]);
    tap.fill(&mut left, &mut right);
    left
}

#[test]
fn a_runner_plays_them_two_refreshes_ahead() {
    let json = r#"{"sounds": {"hop": "h", "far": "h"}, "events": {"hop": {"sound": "hop"},
        "far": {"sound": "far", "falloff": {"inner": 1, "outer": 2}}}}"#;
    let bank = Bank::new(json, &[("h", steady(500, 1_000))]).unwrap();
    let mut device = Pretend::default();
    let mut runner = Runner::<Hopper>::new((), 1).unwrap().with_sounds(bank);
    let mut tap = runner.tap().unwrap();
    assert!(runner.tap().is_none(), "there is one");
    let mut all = Vec::new();
    for frame in 0..6 {
        device.buttons.held = if frame == 1 { keys::A } else { 0 };
        runner.frame(&mut device);
        device.clock += 20_000;
        // The device takes what a refresh lasts.
        all.extend(heard(&mut tap, 882));
    }
    let start = 2 * 882;
    let want = |i: usize| {
        if (start..start + 1_000).contains(&i) {
            500
        } else {
            0
        }
    };
    assert!(all.iter().enumerate().all(|(i, sample)| *sample == want(i)));
    assert_eq!(device.log.len(), 1);
    assert!(
        device.log[0].starts_with("sound: far: falloff"),
        "{}",
        device.log[0]
    );
    // Put away, the runner sends nothing more and what is there runs out.
    runner.suspend(&mut device);
    assert_eq!(tap.fill(&mut [0; 2_000], &mut [0; 2_000]), 882);
    assert!(Runner::<Hopper>::new((), 1).unwrap().tap().is_none());
}
