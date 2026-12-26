//! Which fingers landed, stayed and lifted this tick (phone input contract). [`Inputs::fingers`](crate::Inputs::fingers)
//! says only where each finger is; [`Touches`] compares it with the last tick. A game keeps one in its state, where it
//! saves and hashes with the rest.

use crate::{Finger, HashState, StateHasher};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
enum Phase {
    Landed,
    Held,
    Lifted,
}

/// One finger, from the tick it lands to the tick after its last. Positions are in screen space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Touch {
    /// Its index in [`Inputs::fingers`](crate::Inputs::fingers), its own until it lifts.
    pub place: usize,
    /// Where it is, or for a finger that lifted, where it last was.
    pub pos: [i16; 2],
    /// Where it landed.
    pub start: [i16; 2],
    /// How far it moved since the last tick.
    pub moved: [i16; 2],
    phase: Phase,
}

impl Touch {
    /// How far it is from where it landed.
    pub fn travel(&self) -> [i16; 2] {
        between(self.start, self.pos)
    }

    /// Whether it is inside the rectangle with its top left corner at `corner`, for a button the game draws itself.
    pub fn is_in(&self, corner: [i16; 2], size: [i16; 2]) -> bool {
        (0..2).all(|axis| {
            let into = i32::from(self.pos[axis]) - i32::from(corner[axis]);
            (0..i32::from(size[axis])).contains(&into)
        })
    }
}

/// Every finger on the screen, compared with the last tick.
///
/// ```
/// use game::touches::Touches;
/// use game::{Finger, Inputs};
///
/// let mut touches = Touches::default();
/// let mut inputs = Inputs::default();
/// inputs.fingers[0] = Some(Finger { pos: [1200, 650] });
/// touches.tick(&inputs.fingers);
/// let jump = touches.landed().any(|t| t.is_in([1100, 600], [150, 100]));
/// assert!(jump);
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Touches {
    places: [Option<Touch>; 5],
}

impl Touches {
    /// Takes in one tick's fingers. Call it once a tick, before asking anything.
    pub fn tick(&mut self, fingers: &[Option<Finger>; 5]) {
        for (place, (touch, finger)) in self.places.iter_mut().zip(fingers).enumerate() {
            let before = touch.filter(|t| t.phase != Phase::Lifted);
            *touch = match (before, finger) {
                (None, None) => None,
                (None, Some(finger)) => Some(Touch {
                    place,
                    pos: finger.pos,
                    start: finger.pos,
                    moved: [0; 2],
                    phase: Phase::Landed,
                }),
                (Some(before), Some(finger)) => Some(Touch {
                    pos: finger.pos,
                    moved: between(before.pos, finger.pos),
                    phase: Phase::Held,
                    ..before
                }),
                (Some(before), None) => Some(Touch {
                    moved: [0; 2],
                    phase: Phase::Lifted,
                    ..before
                }),
            };
        }
    }

    /// The fingers that landed this tick.
    pub fn landed(&self) -> impl Iterator<Item = Touch> {
        self.all().filter(|t| t.phase == Phase::Landed)
    }

    /// Every finger on the screen, those that landed this tick too.
    pub fn held(&self) -> impl Iterator<Item = Touch> {
        self.all().filter(|t| t.phase != Phase::Lifted)
    }

    /// The fingers that were on the screen last tick and are not now.
    pub fn lifted(&self) -> impl Iterator<Item = Touch> {
        self.all().filter(|t| t.phase == Phase::Lifted)
    }

    fn all(&self) -> impl Iterator<Item = Touch> {
        self.places.into_iter().flatten()
    }
}

impl HashState for Touches {
    fn hash(&self, h: &mut StateHasher) {
        for touch in &self.places {
            let phase = touch.map(|t| t.phase as u8);
            h.write(&phase);
            if let Some(touch) = touch {
                h.write(&touch.pos);
                h.write(&touch.start);
                h.write(&touch.moved);
            }
        }
    }
}

fn between(from: [i16; 2], to: [i16; 2]) -> [i16; 2] {
    core::array::from_fn(|axis| to[axis].saturating_sub(from[axis]))
}
