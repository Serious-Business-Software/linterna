//! Knockabout's brawlers come in through the engine's Aseprite import: every brawler has all eight tagged
//! animations with the artist's frame timing, and a move can be played faster or slower than drawn.

use linterna::game::Clip;
use samples::brawl::roster::{Anim, Brawler};

const ANIMS: [Anim; 8] = [
    Anim::Idle,
    Anim::Walk,
    Anim::Jab,
    Anim::Heavy,
    Anim::Hit,
    Anim::Ko,
    Anim::Win,
    Anim::Intro,
];

fn ticks(clip: &Clip) -> Vec<u32> {
    clip.frames().iter().map(|f| f.ticks).collect()
}

#[test]
fn every_brawler_has_every_animation_at_the_artists_timing() {
    for brawler in Brawler::ALL {
        let counts: Vec<usize> = ANIMS
            .iter()
            .map(|a| brawler.clip(*a).frames().len())
            .collect();
        assert_eq!(counts, [4, 6, 4, 5, 2, 5, 4, 4], "{brawler:?}");
        // 60, 50, 80 and 90 ms at 60 ticks a second, rounded on the running total.
        assert_eq!(ticks(&brawler.clip(Anim::Jab)), [4, 3, 4, 6], "{brawler:?}");
        assert_eq!(ticks(&brawler.clip(Anim::Heavy)), [5, 5, 3, 6, 7]);
        assert_eq!(ticks(&brawler.clip(Anim::Ko)).iter().sum::<u32>(), 50);
        // The tags follow each other in the file: idle starts at frame 0, intro ends at frame 33.
        let first = brawler.clip(Anim::Idle).frames()[0];
        assert_eq!((first.sprite, first.frame), (brawler.sprite(), 0));
        let last = *brawler.clip(Anim::Intro).frames().last().unwrap();
        assert_eq!(last.frame, 33);
    }
    assert_ne!(Brawler::Rook.sprite(), Brawler::Pip.sprite());
    assert_eq!(Brawler::Rook.frame_ticks(Anim::Jab, 150), [6, 5, 6, 9]);
    assert_eq!(Brawler::Pip.frame_ticks(Anim::Jab, 50), [2, 2, 2, 3]);
}
