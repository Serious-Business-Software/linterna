//! Time the host-side video caption update without audio devices or decoding.
use audio::captions::Captions;
use std::{hint::black_box, time::Instant};

fn main() {
    for (name, count, change) in [
        ("one repeated", 1, false),
        ("three repeated", 3, false),
        ("three changing", 3, true),
        ("32 overlapping", 32, true),
        ("256 overlapping", 256, true),
    ] {
        let cues = [0, 1].map(|phase| {
            (0..count)
                .map(|id| format!("caption number {id} for scene {phase}"))
                .collect::<Vec<_>>()
        });
        let mut c = Captions::default();
        let mut times = Vec::new();
        let iterations = if count < 4 { 50_000 } else { 32_768 / count };
        for round in 0..11 {
            let start = Instant::now();
            for tick in 0..iterations {
                c.set_video(black_box(&cues[usize::from(change && tick % 2 == 1)]));
                black_box(c.shown());
            }
            if round > 1 {
                times.push(start.elapsed().as_secs_f64() * 1e9 / f64::from(iterations));
            }
        }
        times.sort_by(f64::total_cmp);
        println!("{name},{:.2}", times[4]);
    }
}

#[test]
fn caption_replacement_reuses_storage() {
    let mut c = Captions::default();
    c.set_video(&["a long line with room to spare".to_owned()]);
    let space = c.shown()[0].text.capacity();
    c.set_video(&["short".to_owned()]);
    assert!(c.shown()[0].text.capacity() >= space);
}

#[test]
fn overflow_preserves_first_occurrences_and_sound_order() {
    for n in 0..=48 {
        let mut c = Captions::default();
        c.push_line("effect".into(), None);
        c.advance(99);
        let input: Vec<_> = (0..n)
            .map(|i| {
                if i % 5 == 0 {
                    String::new()
                } else {
                    format!("cue {}", i % 11)
                }
            })
            .collect();
        let mut expected = vec!["effect".to_owned()];
        for line in &input {
            if !line.is_empty() && !expected.contains(line) {
                expected.push(line.clone());
            }
        }
        c.set_video(&input);
        assert_eq!(c.lines(), expected[expected.len().saturating_sub(3)..]);
        if expected.len() <= 3 {
            assert_eq!(c.shown()[0].left_ns, audio::captions::CAPTION_NS - 99);
        }
        c.set_video(&[]);
        assert_eq!(c.shown().len(), usize::from(expected.len() <= 3));
    }
}
