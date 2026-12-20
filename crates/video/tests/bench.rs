//! The headless video bench: frozen operation counts and peak-byte budgets on the committed clip.

use video::bench::{self, BUDGETS};
use video::{FRAME_CACHE, MAX_OGG_PAGE_BYTES, READ_BUFFER};

const CLIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../samples/videos/intro.ogv");

#[test]
fn the_bench_counts_match_the_frozen_budgets() {
    let clip = std::fs::read(CLIP).unwrap_or_else(|e| panic!("reading {CLIP}: {e}"));
    let first = bench::run(&clip).unwrap();
    println!("counts: {:?}", first.counts);
    for (name, time) in &first.sections {
        println!("{name}: {:.3} ms", time.as_secs_f64() * 1000.0);
    }
    assert_eq!(first.sections.len(), 4, "probe, decode, seeks, audio");
    assert_eq!(first.counts.frames_decoded, BUDGETS.frames_decoded);
    assert_eq!(first.counts.packets_decoded, BUDGETS.packets_decoded);
    assert_eq!(first.counts.pages_read, BUDGETS.pages_read);
    assert_eq!(first.counts.seek_keyframes, BUDGETS.seek_keyframes);
    assert_eq!(first.counts.seek_decodes, BUDGETS.seek_decodes);
    assert_eq!(first.counts.audio_packets, BUDGETS.audio_packets);
    assert_eq!(
        first.counts.audio_frames_pushed,
        BUDGETS.audio_frames_pushed
    );
    assert!(first.counts.peak_rgba_bytes <= BUDGETS.peak_rgba_bytes);
    assert!(first.counts.peak_compressed_bytes <= BUDGETS.peak_compressed_bytes);
    assert!(first.counts.peak_audio_bytes <= BUDGETS.peak_audio_bytes);
    assert_eq!(BUDGETS.frames_decoded, 48);
    assert_eq!(BUDGETS.audio_frames_pushed, 96_000);
    assert!(BUDGETS.peak_compressed_bytes <= (READ_BUFFER + MAX_OGG_PAGE_BYTES) as u64);
    assert_eq!(READ_BUFFER + MAX_OGG_PAGE_BYTES, 130_843);
    assert!(BUDGETS.peak_rgba_bytes <= ((FRAME_CACHE + 1) * 320 * 180 * 4) as u64);
    assert_eq!((FRAME_CACHE + 1) * 320 * 180 * 4, 921_600);
    assert!(BUDGETS.peak_audio_bytes <= (2 * audio::stream::MAX_DIRECTED_FRAMES * 4) as u64);
    assert_eq!(2 * audio::stream::MAX_DIRECTED_FRAMES * 4, 65_536);
    let second = bench::run(&clip).unwrap();
    assert_eq!(
        second.counts, first.counts,
        "a second run gives the same counts"
    );
}
