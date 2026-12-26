//! A face camera's readings as the face a tick records.
//!
//! A host hands [`FaceSampler::read`] each reading in the phone's own axes and says how the screen is turned; the
//! runner takes one [`Face`] a tick. Raw gaze trembles by a finger's width, so it is smoothed here, before it is
//! recorded: hard while the eyes rest and little while they move, which is the One Euro filter.

use super::ScreenTurn;
use game::face::Face;

/// The face is gone when it has not been seen for this long.
const LOST_SECONDS: f32 = 0.3;
/// An eye this closed says nothing about where it looks, so the gaze stays put.
const BLINKING: f32 = 0.5;
/// The smoothing of the gaze, in millimetres, and of the head, in degrees: how many times a second it follows at
/// rest, and how much faster for each unit a second of movement.
const GAZE: Smoothing = Smoothing(1.2, 0.012);
const HEAD: Smoothing = Smoothing(3.0, 0.05);

/// One reading of the face, in the phone's own axes: x to its right, y to its top and z out of its screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FaceReading {
    /// Where the eyes' lines meet the plane of the screen, in millimetres from the camera.
    pub gaze: [f32; 2],
    /// How closed the player's own left and right eyes are, from 0 to 1.
    pub closed: [f32; 2],
    /// The way the nose points and the way the top of the head points, each of length one.
    pub forward: [f32; 3],
    pub up: [f32; 3],
    /// The time since the last reading.
    pub seconds: f32,
}

#[derive(Clone, Copy)]
struct Smoothing(f32, f32);

/// One smoothed number and how fast it moves.
#[derive(Clone, Copy, Debug, Default)]
struct Smooth {
    value: f32,
    speed: f32,
}

impl Smooth {
    fn follow(&mut self, to: f32, seconds: f32, Smoothing(rest, quicker): Smoothing) {
        let share = |times: f32| {
            let turn = std::f32::consts::TAU * times * seconds;
            turn / (turn + 1.0)
        };
        self.speed += share(1.0) * ((to - self.value) / seconds - self.speed);
        self.value += share(rest + quicker * self.speed.abs()) * (to - self.value);
    }
}

/// Turns readings into each tick's [`Face`].
#[derive(Clone, Debug, Default)]
pub struct FaceSampler {
    turn: ScreenTurn,
    /// The gaze and then the head; `None` with no face in view.
    seen: Option<[Smooth; 5]>,
    closed: [f32; 2],
    unseen_seconds: f32,
}

impl FaceSampler {
    /// Sets how the screen is turned, for the readings from now on.
    pub fn set_turn(&mut self, turn: ScreenTurn) {
        if turn != self.turn {
            self.turn = turn;
            self.stop();
        }
    }

    /// Takes in one reading. One that holds anything but numbers is ignored.
    pub fn read(&mut self, reading: FaceReading) {
        let [x, y] = reading.gaze;
        let [gaze, forward, up] =
            [[x, y, 0.0], reading.forward, reading.up].map(|v| self.turn.apply(v));
        let degrees = |y: f32, x: f32| y.atan2(x).to_degrees();
        let to = [
            gaze[0],
            gaze[1],
            forward[1].clamp(-1.0, 1.0).asin().to_degrees(),
            degrees(forward[0], -forward[2]),
            degrees(up[0], up[1]),
        ];
        let mut parts = to
            .into_iter()
            .chain(reading.closed)
            .chain([reading.seconds]);
        if !parts.all(f32::is_finite) {
            return;
        }
        self.unseen_seconds = 0.0;
        self.closed = reading.closed;
        let blinking = reading.closed.iter().any(|closed| *closed > BLINKING);
        let Some(seen) = self.seen.as_mut() else {
            // The eyes are closed: there is no gaze to start from yet.
            self.seen = (!blinking).then(|| to.map(|value| Smooth { value, speed: 0.0 }));
            return;
        };
        if reading.seconds <= 0.0 {
            return;
        }
        for (i, (smooth, to)) in seen.iter_mut().zip(to).enumerate() {
            match i {
                0 | 1 if blinking => {}
                0 | 1 => smooth.follow(to, reading.seconds, GAZE),
                _ => smooth.follow(to, reading.seconds, HEAD),
            }
        }
    }

    /// A frame of `seconds` in which the camera saw no face.
    pub fn unseen(&mut self, seconds: f32) {
        self.unseen_seconds += seconds;
        if self.unseen_seconds > LOST_SECONDS {
            self.seen = None;
        }
    }

    /// The camera stopped: there is no face until the next reading.
    pub fn stop(&mut self) {
        self.seen = None;
    }

    /// The face one tick records, or `None` with no face in view.
    pub fn take(&self) -> Option<Face> {
        let tenths = self.seen?.map(|s| (s.value * 10.0).round() as i16);
        let [x, y, head @ ..] = tenths;
        Some(Face {
            gaze: [x, y],
            closed: self
                .closed
                .map(|c| (c.clamp(0.0, 1.0) * 100.0).round() as u8),
            head,
        })
    }
}
