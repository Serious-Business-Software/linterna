//! ARKit's face anchors as face readings. Plain code, so it is tested on every platform; `ios_native::face` runs the
//! camera.

use super::FaceReading;

/// A 4 by 4 matrix as its columns, as ARKit has them.
pub type Columns = [[f32; 4]; 4];

/// One `ARFaceAnchor` that is in view, and the camera that saw it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppleFaceSample {
    /// `ARCamera.transform` and the anchor's `transform`, which take each one's axes to the session's.
    pub camera: Columns,
    pub face: Columns,
    /// `leftEyeTransform` and `rightEyeTransform`, which take an eye's axes to the face's. An eye looks along z.
    pub eyes: [Columns; 2],
    /// `eyeBlinkLeft` and `eyeBlinkRight`.
    pub closed: [f32; 2],
    /// Seconds since the phone started.
    pub timestamp: f64,
}

/// Turns samples into readings.
#[derive(Clone, Debug, Default)]
pub struct AppleFace {
    timestamp: Option<f64>,
}

impl AppleFace {
    /// The reading for a sample, or `None` for one already read and for eyes that do not look towards the screen.
    pub fn reading(&mut self, sample: AppleFaceSample) -> Option<FaceReading> {
        let before = self.timestamp.replace(sample.timestamp);
        if before == Some(sample.timestamp) {
            return None;
        }
        // The face's axes, and a place in them, as the phone has them.
        let turn = |v: [f32; 3]| phone(unrotate(&sample.camera, rotate(&sample.face, v)));
        let place = |v: [f32; 3]| {
            let v = rotate(&sample.face, v);
            let from = |i: usize| v[i] + sample.face[3][i] - sample.camera[3][i];
            phone(unrotate(&sample.camera, std::array::from_fn(from)))
        };
        let mut gaze = [0.0; 2];
        for eye in &sample.eyes {
            let [at, way] = [place(part(eye[3])), turn(part(eye[2]))];
            // The screen is the plane through the camera, and an eye that hardly points at it meets it far away.
            if at[2] <= 0.0 || way[2] > -0.2 {
                return None;
            }
            for (sum, axis) in gaze.iter_mut().zip(0..) {
                *sum += (at[axis] - way[axis] * at[2] / way[2]) * 1000.0 / 2.0;
            }
        }
        Some(FaceReading {
            gaze,
            closed: sample.closed,
            forward: turn([0.0, 0.0, 1.0]),
            up: turn([0.0, 1.0, 0.0]),
            seconds: before.map_or(0.0, |before| (sample.timestamp - before) as f32),
        })
    }
}

/// The front camera looks along its own -z, out of the screen, with x along the phone to its bottom edge, however the
/// phone is held. Apple's page for `ARCamera.transform` has z out of the screen, which is the back camera's.
fn phone([x, y, z]: [f32; 3]) -> [f32; 3] {
    [-y, -x, -z]
}

fn part([x, y, z, _]: [f32; 4]) -> [f32; 3] {
    [x, y, z]
}

fn rotate(m: &Columns, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|row| (0..3).map(|column| m[column][row] * v[column]).sum())
}

/// The inverse of [`rotate`], for a matrix that only turns and moves.
fn unrotate(m: &Columns, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|column| (0..3).map(|row| m[column][row] * v[row]).sum())
}
