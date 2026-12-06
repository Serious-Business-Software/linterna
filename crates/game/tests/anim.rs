use game::{Atlas, AtlasSprite, Clip, Playback, SpriteId};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[
        AtlasSprite::new("a", 0, 1),
        AtlasSprite::new("b", 1, 1),
        AtlasSprite::new("c", 2, 1),
    ],
};

const A: SpriteId = SpriteId::new(&ATLAS, 0);
const B: SpriteId = SpriteId::new(&ATLAS, 1);
const C: SpriteId = SpriteId::new(&ATLAS, 2);

#[test]
fn looping_plays_each_frame_for_its_duration_and_wraps() {
    let clip = Clip::new(vec![A, B, C], 2, Playback::Loop).unwrap();
    assert_eq!(
        [0, 1, 2, 3, 4, 5, 6, 7].map(|tick| clip.frame_at(tick)),
        [A, A, B, B, C, C, A, A]
    );
    assert_eq!(clip.frame_at(u64::MAX), B);
    assert!(!clip.finished(u64::MAX));
}

#[test]
fn once_holds_the_final_frame_through_and_after_completion() {
    let clip = Clip::new(vec![A, B, C], 2, Playback::Once).unwrap();
    assert_eq!(
        [0, 2, 4, 6, u64::MAX].map(|tick| clip.frame_at(tick)),
        [A, B, C, C, C]
    );
    assert!(!clip.finished(5));
    assert!(clip.finished(6));
    assert_eq!(clip.frame_index_changed(5, 6), None);
}

#[test]
fn ping_pong_reverses_without_repeating_end_frames() {
    let clip = Clip::new(vec![A, B, C], 1, Playback::PingPong).unwrap();
    assert_eq!(
        [0, 1, 2, 3, 4, 5, 6, 7].map(|tick| clip.frame_at(tick)),
        [A, B, C, B, A, B, C, B]
    );
    assert!(!clip.finished(u64::MAX));
    let single = Clip::new(vec![A], 1, Playback::PingPong).unwrap();
    assert_eq!(single.frame_at(u64::MAX), A);
    assert_eq!(single.frame_index_changed(0, u64::MAX), None);
}

#[test]
fn events_compare_the_zero_based_indices_even_for_duplicate_sprites() {
    let clip = Clip::new(vec![A, B, B], 2, Playback::Loop).unwrap();
    assert_eq!(clip.frame_index_changed(0, 1), None);
    assert_eq!(clip.frame_index_changed(1, 2), Some(1));
    assert_eq!(clip.frame_index_changed(3, 4), Some(2));
    assert_eq!(clip.frame_index_changed(5, 6), Some(0));
    assert_eq!(clip.frame_index_changed(0, 6), None);
    let reverse = Clip::new(vec![A, B, C], 2, Playback::PingPong).unwrap();
    assert_eq!(reverse.frame_index_changed(5, 6), Some(1));
}

#[test]
fn a_clip_needs_at_least_one_frame_and_a_positive_duration_per_frame() {
    assert!(Clip::new(vec![], 1, Playback::Loop).is_none());
    assert!(Clip::new(vec![A], 0, Playback::Once).is_none());
}
