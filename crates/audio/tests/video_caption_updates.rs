//! Long runs of video lines, sounds and passing time, against a plain model that makes every line anew.

use audio::captions::{CAPTION_NS, Captions, MAX_CAPTIONS, Side};
use fixed::{rand, rand_below};

/// A caption as the model keeps it: text, side, time left (none for a video line).
type Line = (String, Option<Side>, Option<u64>);

#[derive(Default)]
struct Model(Vec<Line>);

impl Model {
    fn trim(&mut self) {
        while self.0.len() > MAX_CAPTIONS {
            let sound = self.0.iter().position(|l| l.2.is_some());
            self.0.remove(sound.unwrap_or(0));
        }
    }

    fn push(&mut self, text: &str, side: Option<Side>) {
        self.0
            .retain(|l| l.2.is_none() || l.0 != text || l.1 != side);
        let sounds = self.0.iter().filter(|l| l.2.is_some()).count();
        self.0
            .insert(sounds, (text.to_owned(), side, Some(CAPTION_NS)));
        self.trim();
    }

    fn video(&mut self, lines: &[String]) {
        self.0.retain(|l| l.2.is_some());
        let mut told: Vec<&String> = Vec::new();
        for line in lines {
            if !line.is_empty() && !told.contains(&line) {
                told.push(line);
                self.0.push((line.clone(), None, None));
            }
        }
        self.trim();
    }

    fn pass(&mut self, ns: u64) {
        for left in self.0.iter_mut().filter_map(|l| l.2.as_mut()) {
            *left = left.saturating_sub(ns);
        }
        self.0.retain(|l| l.2 != Some(0));
    }
}

fn check(captions: &Captions, model: &Model, at: &str) {
    let shown: Vec<Line> = captions
        .shown()
        .iter()
        .map(|c| (c.text.clone(), c.side, Some(c.left_ns)))
        .collect();
    let want: Vec<Line> = model
        .0
        .iter()
        .map(|(text, side, left)| (text.clone(), *side, Some(left.unwrap_or(u64::MAX))))
        .collect();
    assert_eq!(shown, want, "{at}");
    // Which of them are video lines shows when a menu hides those.
    let sounds = model.0.iter().filter(|l| l.2.is_some()).count();
    assert_eq!(
        captions.lines_with_video(false),
        captions.lines()[..sounds],
        "{at}"
    );
}

#[test]
fn long_runs_match_the_plain_model() {
    // Sounds and video lines share some texts, and lines differ in length.
    let words = [
        "",
        "a",
        "door",
        "a",
        "a long line with room to spare",
        "rain",
        "hm",
        "ü",
    ];
    let sides = [None, Some(Side::Left), Some(Side::Right)];
    let (mut full, mut mixed) = (0, 0);
    for seed in 0..60 {
        let (mut captions, mut model) = (Captions::default(), Model::default());
        for step in 0..200 {
            let pick = |n, below| rand_below(rand(seed, step, n, 4), below);
            match pick(0, 8) {
                0 | 1 => {
                    let text = words[1 + pick(1, 7) as usize];
                    let side = sides[pick(2, 3) as usize];
                    captions.push_line(text.to_owned(), side);
                    model.push(text, side);
                }
                2 => {
                    // Now and then exactly the whole time of a caption.
                    let ns = [1, CAPTION_NS / 3, CAPTION_NS][pick(1, 3) as usize];
                    captions.advance(ns);
                    model.pass(ns);
                }
                3 if pick(1, 6) == 0 => {
                    captions.clear();
                    model.0.clear();
                }
                _ => {
                    let count = [0, 1, 2, 3, 4, 12][pick(1, 6) as usize];
                    let lines: Vec<String> = (0..count)
                        .map(|i| words[pick(10 + i, 8) as usize].to_owned())
                        .collect();
                    // Most hosts set the same lines again on every frame.
                    for _ in 0..=pick(3, 2) {
                        captions.set_video(&lines);
                        model.video(&lines);
                    }
                }
            }
            check(&captions, &model, &format!("run {seed}, step {step}"));
            let video = model.0.iter().filter(|l| l.2.is_none()).count();
            full += u32::from(video == MAX_CAPTIONS);
            mixed += u32::from(video > 0 && video < model.0.len());
        }
    }
    assert!(full > 500 && mixed > 500, "{full} {mixed}");
}

#[test]
fn only_empty_lines_clear_the_video_and_keep_the_sounds() {
    let mut c = Captions::default();
    c.push_line("door".to_owned(), Some(Side::Left));
    c.set_video(&["one".to_owned(), "two".to_owned()]);
    c.advance(5);
    c.set_video(&[String::new(), String::new()]);
    assert_eq!(c.lines(), ["< door"]);
    assert_eq!(c.shown()[0].left_ns, CAPTION_NS - 5);
}
