//! Clips whose frames have their own durations, and atlas frames within one sprite (lane Q-2).

use game::{Atlas, AtlasSprite, Clip, ClipFrame, Playback, SpriteId, millis_to_ticks};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[AtlasSprite::new("hero", 0, 4), AtlasSprite::new("b", 4, 1)],
};

const HERO: SpriteId = SpriteId::new(&ATLAS, 0);
const B: SpriteId = SpriteId::new(&ATLAS, 1);

fn frame(frame: u16, ticks: u32) -> ClipFrame {
    ClipFrame {
        sprite: HERO,
        frame,
        ticks,
    }
}

#[test]
fn uneven_frames_loop_for_their_own_durations() {
    let clip =
        Clip::from_frames(vec![frame(0, 1), frame(1, 3), frame(2, 2)], Playback::Loop).unwrap();
    let shown: Vec<u16> = (0..8).map(|t| clip.sprite_frame_at(t).1).collect();
    assert_eq!(shown, [0, 1, 1, 1, 2, 2, 0, 1]);
    assert_eq!(clip.sprite_frame_at(6).0, HERO);
    assert_eq!(clip.frame_index_changed(0, 1), Some(1));
    assert_eq!(clip.frame_index_changed(1, 3), None);
    assert!(!clip.finished(u64::MAX));
    assert_eq!(clip.frames().len(), 3);
}

#[test]
fn uneven_once_holds_the_last_frame_after_the_total() {
    let clip = Clip::from_frames(vec![frame(3, 2), frame(1, 5)], Playback::Once).unwrap();
    let shown: Vec<u16> = [0, 1, 2, 6, 7, u64::MAX]
        .iter()
        .map(|&t| clip.sprite_frame_at(t).1)
        .collect();
    assert_eq!(shown, [3, 3, 1, 1, 1, 1]);
    assert!(!clip.finished(6));
    assert!(clip.finished(7));
}

#[test]
fn uneven_ping_pong_bounces_without_repeating_the_ends() {
    let clip = Clip::from_frames(
        vec![frame(0, 1), frame(1, 2), frame(2, 1)],
        Playback::PingPong,
    )
    .unwrap();
    let shown: Vec<u16> = (0..8).map(|t| clip.sprite_frame_at(t).1).collect();
    assert_eq!(shown, [0, 1, 1, 2, 1, 1, 0, 1]);
    let single = Clip::from_frames(vec![frame(2, 3)], Playback::PingPong).unwrap();
    assert_eq!(single.sprite_frame_at(u64::MAX).1, 2);
}

#[test]
fn uniform_clips_still_show_frame_zero_of_each_sprite() {
    let clip = Clip::new(vec![HERO, B], 2, Playback::Loop).unwrap();
    assert_eq!(clip.sprite_frame_at(2), (B, 0));
    assert_eq!(clip.frames()[0], frame(0, 2));
}

#[test]
fn empty_lists_and_zero_durations_make_no_clip() {
    assert!(Clip::from_frames(vec![], Playback::Loop).is_none());
    assert!(Clip::from_frames(vec![frame(0, 1), frame(1, 0)], Playback::Loop).is_none());
    assert!(Clip::from_millis(HERO, &[], 60, Playback::Loop).is_none());
    assert!(Clip::from_millis(HERO, &[(0, 100)], 0, Playback::Loop).is_none());
}

#[test]
fn milliseconds_round_on_running_totals_so_clips_never_drift() {
    assert_eq!(millis_to_ticks(&[100, 100, 100], 60), [6, 6, 6]);
    // 50 ms is 3 ticks at 60 Hz; 25 ms is 1.5, so totals of 1.5, 3, 4.5 and 6 round to 2, 3, 5 and 6.
    assert_eq!(millis_to_ticks(&[25, 25, 25, 25], 60), [2, 1, 2, 1]);
    // A frame too short for a tick still gets one, and the next is measured from there.
    assert_eq!(millis_to_ticks(&[1, 1, 100], 30), [1, 1, 1]);
    assert_eq!(millis_to_ticks(&[1000], 30), [30]);
    let clip = Clip::from_millis(HERO, &[(2, 100), (0, 50)], 60, Playback::Loop).unwrap();
    assert_eq!(clip.frames(), [frame(2, 6), frame(0, 3)]);
}
