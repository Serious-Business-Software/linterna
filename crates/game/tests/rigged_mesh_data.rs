//! Meshes with a skin made in code: what is refused, what makes two the same, what a save keeps, and the box in a pose.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{GeneratedMesh3d, MeshData3d, RiggedMesh3d, SkinError3d, SkinWeights3d};
use game::{HashState, StateHasher};

fn at(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

fn mesh(positions: Vec<Vec3Fx>) -> GeneratedMesh3d {
    let indices = (0..positions.len() as u32 / 3 * 3).collect();
    GeneratedMesh3d::new(MeshData3d {
        positions,
        indices,
        ..MeshData3d::default()
    })
    .unwrap()
}

fn three() -> GeneratedMesh3d {
    mesh(vec![at(0, 0, 0), at(100, 0, 0), at(0, 100, 0)])
}

fn skin() -> Vec<SkinWeights3d> {
    let half = SkinWeights3d::between(5, 2, Fx::ratio(1, 4));
    vec![SkinWeights3d::one(2), half, SkinWeights3d::one(300)]
}

fn hash(of: &RiggedMesh3d) -> fixed::StateHash {
    let mut h = StateHasher::new();
    of.hash(&mut h);
    h.finish()
}

#[test]
fn a_skin_that_does_not_fit_is_named() {
    let refused = |skin| RiggedMesh3d::new(three(), skin).unwrap_err();
    let short = SkinError3d::WrongLength {
        count: 2,
        positions: 3,
    };
    assert_eq!(refused(skin()[..2].to_vec()), short);
    let with = |weights: [i32; 4]| {
        let mut skin = skin();
        skin[1].weights = weights.map(Fx);
        refused(skin)
    };
    let bad = SkinError3d::BadWeights { at: 1 };
    assert_eq!(with([0; 4]), bad);
    assert_eq!(with([65_536, 0, -1, 0]), bad);
    assert_eq!(with([i32::MIN, 1, 1, 1]), bad);
}

#[test]
fn a_mesh_has_at_most_64_joints_that_do_something() {
    let build = |count: u16| {
        let positions = (0..count).map(|i| at(i32::from(i), 0, 0)).collect();
        // Each also names a joint of its own that does nothing.
        let one = |i: u16| SkinWeights3d {
            joints: [i * 7, 1_000 + i, 0, 0],
            ..SkinWeights3d::one(0)
        };
        RiggedMesh3d::new(mesh(positions), (0..count).map(one).collect())
    };
    let most = build(64).unwrap();
    assert!(most.joints().eq((0..64).map(|i| i * 7)));
    let error = SkinError3d::TooManyJoints {
        count: 65,
        most: 64,
    };
    assert_eq!(build(65).unwrap_err(), error);
    assert!(error.to_string().contains("split it"));
}

#[test]
fn equal_numbers_are_one_mesh_and_others_are_not() {
    let make = |change: fn(&mut Vec<SkinWeights3d>)| {
        let mut skin = skin();
        change(&mut skin);
        RiggedMesh3d::new(three(), skin).unwrap()
    };
    let first = make(|_| {});
    let again = make(|_| {});
    assert!(first == again && hash(&first) == hash(&again));
    let others = [
        make(|s| s[0].joints[0] = 3),
        make(|s| s[1].weights[0] = Fx::ONE),
        RiggedMesh3d::new(mesh(vec![Vec3Fx::ZERO; 3]), skin()).unwrap(),
    ];
    for other in others {
        assert!(first != other && hash(&first) != hash(&other), "{other:?}");
    }
}

#[test]
fn a_save_keeps_it_and_a_damaged_one_is_refused() {
    let first = RiggedMesh3d::new(three(), skin()).unwrap();
    let text = serde_json::to_string(&first).unwrap();
    let back: RiggedMesh3d = serde_json::from_str(&text).unwrap();
    assert!(back == first && hash(&back) == hash(&first));
    let problem = |from: &str, to: &str| {
        assert!(text.contains(from), "{text}");
        let damaged = text.replacen(from, to, 1);
        let found = serde_json::from_str::<RiggedMesh3d>(&damaged);
        found.unwrap_err().to_string()
    };
    assert!(problem("[65536,0,0,0]", "[-1,0,0,0]").contains("position 0"));
    assert!(problem(",[[300,0,0,0],[65536,0,0,0]]", "").contains("2 skin weights"));
    assert!(problem("[300,", "[70000,").contains("70000"));
    assert!(problem("\"skin\"", "\"bones\"").contains("bones"));
    assert!(problem("\"indices\":[0", "\"indices\":[9").contains("9"));
}

#[test]
fn the_box_follows_the_pose() {
    let two = [SkinWeights3d::one(0), SkinWeights3d::one(1)];
    let places = vec![at(0, 0, 0), at(100, 0, 0)];
    let body = RiggedMesh3d::new(mesh(places), two.to_vec()).unwrap();
    let still = Some([at(0, 0, 0), at(100, 0, 0)]);
    // Joints that the pose does not have stay.
    assert_eq!(body.bounds(&[]), still);
    let up = Affine3::from_trs(at(0, 300, 0), QuatFx::IDENTITY, Vec3Fx::ONE);
    let pose = [
        Affine3::from_trs(Vec3Fx::ZERO, QuatFx::IDENTITY, Vec3Fx::ONE),
        up,
    ];
    assert_eq!(body.bounds(&pose), Some([at(0, 0, 0), at(100, 300, 0)]));
    let pos = WorldPos3::ORIGIN.offset(at(1_000, 0, 0));
    let twice = Vec3Fx::splat(Fx::from_int(2));
    let (middle, half) = body.box_at(&pose, pos, QuatFx::IDENTITY, twice).unwrap();
    assert_eq!(middle, WorldPos3::ORIGIN.offset(at(1_100, 300, 0)));
    assert_eq!(half, at(100, 300, 0));
    let none = RiggedMesh3d::new(GeneratedMesh3d::default(), Vec::new()).unwrap();
    assert_eq!(none.bounds(&pose), None);
}

/// Numbers that look random and are the same every time.
struct Mix(u32);

impl Mix {
    fn from(&mut self, low: i32, high: i32) -> i32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        low + ((self.0 >> 8) % (high - low) as u32) as i32
    }

    fn place(&mut self) -> Vec3Fx {
        let [x, y, z] = [(); 3].map(|()| self.from(-300, 300));
        at(x, y, z)
    }

    fn bone(&mut self) -> Affine3 {
        let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(self.from(0, 360)));
        let size = Vec3Fx::new(Fx::ratio(self.from(20, 300), 100), Fx::ONE, Fx::ONE);
        Affine3::from_trs(self.place(), turn, size)
    }

    /// Four joints of five, the first with some weight.
    fn weights(&mut self) -> SkinWeights3d {
        SkinWeights3d {
            joints: [(); 4].map(|()| self.from(0, 5) as u16),
            weights: [1, 0, 0, 0].map(|least| Fx(self.from(least, 70_000))),
        }
    }
}

#[test]
fn no_position_leaves_the_box() {
    let mut mix = Mix(7);
    for _ in 0..500 {
        let count = mix.from(1, 20);
        let positions: Vec<_> = (0..count).map(|_| mix.place()).collect();
        let skin: Vec<_> = (0..count).map(|_| mix.weights()).collect();
        let body = RiggedMesh3d::new(mesh(positions.clone()), skin.clone()).unwrap();
        // Sometimes fewer bones than the mesh names.
        let pose: Vec<_> = (0..mix.from(0, 6)).map(|_| mix.bone()).collect();
        let [low, high] = body.bounds(&pose).unwrap();
        for (&p, skin) in positions.iter().zip(&skin) {
            let mut there = [0.0f64; 3];
            let sum: f64 = skin.weights.iter().map(|w| f64::from(w.0)).sum();
            for (joint, weight) in skin.joints.iter().zip(skin.weights) {
                let moved = pose.get(usize::from(*joint)).map_or(p, |b| b.apply(p));
                for (sum_of, v) in there.iter_mut().zip([moved.x, moved.y, moved.z]) {
                    *sum_of += f64::from(v.0) * f64::from(weight.0) / sum;
                }
            }
            let ends = [[low.x, high.x], [low.y, high.y], [low.z, high.z]];
            for (v, [low, high]) in there.iter().zip(ends) {
                // Four of 65,536 parts of a unit for the rounding of the matrices.
                let inside = f64::from(low.0) - 4.0..=f64::from(high.0) + 4.0;
                assert!(inside.contains(v), "{v} {inside:?}");
            }
        }
    }
}
