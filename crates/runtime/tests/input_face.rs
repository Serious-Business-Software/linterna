//! The face camera's readings as recorded faces: ARKit's axes, the screen's four ways up, smoothing, and losing sight.

use game::face::Face;
use runtime::input::{AppleFace, AppleFaceSample, Columns, FaceReading, FaceSampler, ScreenTurn};

const FRAME: f32 = 1.0 / 60.0;

/// A matrix from where each axis goes and where the middle is.
fn columns(x: [f32; 3], y: [f32; 3], z: [f32; 3], at: [f32; 3]) -> Columns {
    let four = |[a, b, c]: [f32; 3], w| [a, b, c, w];
    [four(x, 0.0), four(y, 0.0), four(z, 0.0), four(at, 1.0)]
}

/// A face 300 mm in front of the camera of an upright phone and square to it, its eyes 60 mm apart and looking along
/// `way` in the face's axes. The front camera has x down the phone, y to its left
/// and looks along -z.
fn square_face(way: [f32; 3], timestamp: f64) -> AppleFaceSample {
    let [x, y, z] = way;
    let eye = |side: f32| columns([z, 0.0, -x], [0.0, 1.0, 0.0], [x, y, z], [side, 0.0, 0.0]);
    AppleFaceSample {
        camera: columns([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]),
        // The face's x is the phone's left (camera y), its y the phone's top (camera -x), its z into the screen.
        face: columns(
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -0.3],
        ),
        eyes: [eye(0.03), eye(-0.03)],
        closed: [0.1, 0.2],
        timestamp,
    }
}

fn near(got: &[f32], want: &[f32]) {
    let close = got.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01);
    assert!(close, "{got:?} is not {want:?}");
}

fn steady(gaze: [f32; 2]) -> FaceReading {
    FaceReading {
        gaze,
        forward: [0.0, 0.0, -1.0],
        up: [0.0, 1.0, 0.0],
        seconds: FRAME,
        ..FaceReading::default()
    }
}

#[test]
fn a_square_face_looks_at_the_camera_and_the_eyes_move_the_gaze() {
    let mut apple = AppleFace::default();
    let ahead = apple.reading(square_face([0.0, 0.0, 1.0], 1.0)).unwrap();
    near(&ahead.gaze, &[0.0, 0.0]);
    near(&ahead.forward, &[0.0, 0.0, -1.0]);
    near(&ahead.up, &[0.0, 1.0, 0.0]);
    assert_eq!(ahead.closed, [0.1, 0.2]);
    assert!(apple.reading(square_face([0.0, 0.0, 1.0], 1.0)).is_none());

    // The eyes turn to the player's right, which is the face's -x, and down: 300 mm away, a slope of 1 in 10.
    let slope = |x: f32, y: f32| {
        let long = (x * x + y * y + 1.0).sqrt();
        [x / long, y / long, 1.0 / long]
    };
    let right = apple.reading(square_face(slope(-0.1, 0.0), 1.5)).unwrap();
    near(&right.gaze, &[30.0, 0.0]);
    near(&[right.seconds], &[0.5]);
    let down = apple.reading(square_face(slope(0.0, -0.2), 2.0)).unwrap();
    near(&down.gaze, &[0.0, -60.0]);
    assert!(apple.reading(square_face([1.0, 0.0, 0.0], 3.0)).is_none());
}

#[test]
fn moving_the_whole_session_changes_nothing() {
    let sample = square_face([0.0, 0.0, 1.0], 1.0);
    // A quarter turn about z and a step to the side.
    let shift = |m: Columns| m.map(|[x, y, z, w]| [-y + 5.0 * w, x - 2.0 * w, z + w, w]);
    let moved = AppleFaceSample {
        camera: shift(sample.camera),
        face: shift(sample.face),
        ..sample
    };
    let [a, b] = [sample, moved].map(|s| AppleFace::default().reading(s).unwrap());
    near(&a.gaze, &b.gaze);
    near(&a.forward, &b.forward);
    near(&a.up, &b.up);
}

#[test]
fn the_gaze_and_the_head_follow_the_screen_round() {
    let sine = 30_f32.to_radians().sin();
    let cosine = 30_f32.to_radians().cos();
    let reading = FaceReading {
        gaze: [10.0, -50.0],
        forward: [0.0, sine, -cosine],
        up: [0.0, cosine, sine],
        ..steady([0.0; 2])
    };
    for (turn, gaze) in [
        (ScreenTurn::None, [100, -500]),
        (ScreenTurn::Left, [500, 100]),
        (ScreenTurn::Half, [-100, 500]),
        (ScreenTurn::Right, [-500, -100]),
    ] {
        let mut sampler = FaceSampler::default();
        sampler.set_turn(turn);
        sampler.read(reading);
        assert_eq!(sampler.take().unwrap().gaze, gaze, "{turn:?}");
    }
    let mut sampler = FaceSampler::default();
    sampler.read(reading);
    assert_eq!(sampler.take().unwrap().head, [300, 0, 0], "looking up");
    let head = |forward, up| {
        let mut sampler = FaceSampler::default();
        sampler.read(FaceReading {
            forward,
            up,
            ..steady([0.0; 2])
        });
        sampler.take().unwrap().head
    };
    assert_eq!(head([sine, 0.0, -cosine], [0.0, 1.0, 0.0]), [0, 300, 0]);
    assert_eq!(head([0.0, 0.0, -1.0], [sine, cosine, 0.0]), [0, 0, 300]);
}

#[test]
fn a_trembling_gaze_is_steadied_and_a_real_look_arrives_soon() {
    let mut sampler = FaceSampler::default();
    let mut widest = 0;
    for i in 0..240 {
        let off = [6.0, -5.0, 2.0, -6.0, 4.0, -1.0][i % 6];
        sampler.read(steady([off, -off]));
        if i > 60 {
            widest = widest.max(sampler.take().unwrap().gaze[0].abs());
        }
    }
    assert!(widest < 20, "6 mm of trembling left {widest} tenths");
    let mut frames = 0;
    while sampler.take().unwrap().gaze[0] < 540 {
        sampler.read(steady([60.0, 0.0]));
        frames += 1;
    }
    assert!(frames <= 15, "a look took {frames} frames");
}

#[test]
fn a_blink_holds_the_gaze_and_a_lost_face_ends_it() {
    let mut sampler = FaceSampler::default();
    assert_eq!(sampler.take(), None::<Face>);
    let shut = FaceReading {
        closed: [0.9, 1.4],
        ..steady([0.0, -90.0])
    };
    sampler.read(shut);
    assert_eq!(sampler.take(), None, "no gaze to start from");
    sampler.read(steady([20.0, 20.0]));
    (0..10).for_each(|_| sampler.read(shut));
    let face = sampler.take().unwrap();
    assert_eq!((face.gaze, face.closed), ([200, 200], [90, 100]));

    sampler.read(steady([f32::NAN, 0.0]));
    assert_eq!(sampler.take(), Some(face));
    (0..12).for_each(|_| sampler.unseen(FRAME));
    assert_eq!(sampler.take(), Some(face), "a short gap is bridged");
    (0..12).for_each(|_| sampler.unseen(FRAME));
    assert_eq!(sampler.take(), None);
}
