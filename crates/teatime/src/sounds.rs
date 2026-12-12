//! Teatime's sounds: short clips synthesized once and kept as WAV files, each with a caption (QW-4) so a player who
//! cannot hear them still knows the kettle has started and which side the door is on.

use linterna::Sounds;

/// Every sound, ready for `linterna::play(..).sounds(..)` or an `AudioPlayer`.
pub fn sounds() -> Sounds {
    Sounds::new(include_str!("../audio.json"))
        .file("clock", include_bytes!("../assets/clock.wav"))
        .file("door", include_bytes!("../assets/door.wav"))
        .file("kettle", include_bytes!("../assets/kettle.wav"))
        .file("step", include_bytes!("../assets/step.wav"))
        .file("tin", include_bytes!("../assets/tin.wav"))
}
