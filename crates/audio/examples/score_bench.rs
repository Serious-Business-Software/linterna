//! Run with cargo run --release -p audio --example score_bench.
//! Times the full stereo callback, excluding score preparation and device I/O.
use audio::{
    Bus, Mixer, SoundData,
    score::{Boundary, Cue, Layer, Score, ScorePlayer, Section},
};
use std::{collections::BTreeMap, hint::black_box, sync::Arc, time::Instant};

const RATE: u32 = 48000;
fn track(n: usize, frames: usize) -> Arc<SoundData> {
    let samples = (0..2 * frames)
        .map(|i| ((i + 17 * n) % 257) as f32 / 8192. - 0.015625)
        .collect();
    Arc::new(SoundData {
        sample_rate: RATE,
        channels: 2,
        samples,
    })
}

fn prepare(case: &str, count: usize) -> Mixer {
    let mut mixer = Mixer::new(if case == "fractional44" { 44100 } else { RATE });
    if case == "ordinary" {
        mixer.play_music(track(0, 96000), 1.);
        return mixer;
    }
    let mut bank = BTreeMap::new();
    let mut layers = Vec::new();
    for n in 0..count {
        let sound = n.to_string();
        let gain = match case {
            "sparse" if n > 0 => [0., 1.],
            "ramp" | "fractional_ramp" => [0.1, 1.],
            _ => [1., 1.],
        };
        bank.insert(
            sound.clone(),
            track(
                n,
                if case == "fractional_mixed" {
                    96000 - 113 * n
                } else {
                    96000
                },
            ),
        );
        layers.push(Layer { sound, gain });
    }
    let score = Score {
        bpm: if case.starts_with("fractional") {
            137
        } else {
            120
        },
        beats_per_bar: 4,
        start: "loop".into(),
        sections: [("loop".into(), Section { bars: 1, layers })].into(),
        intensity: None,
        fade_seconds: 0.25,
        cues: [(
            "hit".into(),
            Cue {
                when: Boundary::Beat,
                section: None,
                bridge: None,
                stinger: Some("0".into()),
            },
        )]
        .into(),
    };
    mixer.start_score(ScorePlayer::new(&score, &bank).unwrap());
    if case == "muted" {
        mixer.set_volume(Bus::Music, 0.);
    }
    if case == "fade" {
        mixer.fade_music(120.);
    }
    mixer
}

fn main() {
    println!("case layers frames median_ns/frame p99_us/block");
    for (case, count, frames) in [
        ("ordinary", 1, 512),
        ("steady", 1, 512),
        ("steady", 4, 512),
        ("steady", 32, 512),
        ("sparse", 32, 512),
        ("muted", 32, 512),
        ("fractional", 1, 512),
        ("fractional", 4, 512),
        ("fractional", 8, 512),
        ("fractional", 32, 512),
        ("fractional44", 8, 512),
        ("fractional_mixed", 8, 512),
        ("fractional_ramp", 8, 512),
        ("ramp", 8, 512),
        ("hits", 4, 512),
        ("fade", 8, 512),
        ("steady", 8, 4096),
    ] {
        let mut mixer = prepare(case, count);
        let mut out = vec![0.; frames * 2];
        let mut timings = Vec::new();
        for i in 0..(1_048_576 / frames + 64) {
            if case.ends_with("ramp") && i % 16 == 0 {
                mixer.score_event("", Some(((i / 16 + 1) % 2) as f32));
            }
            if case == "hits" && i % 48 == 0 {
                for _ in 0..8 {
                    mixer.score_event("hit", None);
                }
            }
            let start = Instant::now();
            mixer.render_stereo(black_box(&mut out));
            black_box(&out);
            let elapsed = start.elapsed().as_nanos();
            if i >= 64 {
                timings.push(elapsed);
            }
        }
        timings.sort_unstable();
        let median = timings[timings.len() / 2] as f64 / frames as f64;
        let p99 = timings[timings.len() * 99 / 100] as f64 / 1000.;
        println!("{case} {count} {frames} {median:.2} {p99:.2}");
    }
}
