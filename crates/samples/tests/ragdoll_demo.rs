//! Headless tests and multi-angle 3D captures for the ragdoll sample.

use linterna::d3::Shapes3d;
use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use samples::ragdoll_demo::{RagdollDemo, RagdollDemoConfig};

fn run_to(cfg: RagdollDemoConfig, ticks: u32) -> Session<RagdollDemo> {
    let mut session = Session::<RagdollDemo>::new(cfg, 1, 60).expect("init ragdoll sample");
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session
}

#[test]
fn ragdoll_sample_animates_falls_recovers_and_replays_deterministically() {
    let standing = run_to(RagdollDemoConfig::default(), 20);
    let fallen = run_to(RagdollDemoConfig::default(), 115);
    let mid_blend = run_to(RagdollDemoConfig::default(), 145);
    let recovered = run_to(RagdollDemoConfig::default(), 170);

    let y_stand = standing.state().head_world_y();
    let y_fall = fallen.state().head_world_y();
    let y_mid = mid_blend.state().head_world_y();
    let y_rec = recovered.state().head_world_y();

    assert!(
        y_fall < y_stand.sub_sat(Fx::ratio(2, 5)),
        "head should drop while ragdolled: stand={y_stand:?} fall={y_fall:?}"
    );
    assert!(
        y_fall > Fx::ratio(-1, 5),
        "ragdoll should rest on floor, not fall through: y_fall={y_fall:?}"
    );
    assert!(
        y_mid > y_fall && y_rec > y_mid,
        "head should rise back during blend recovery: fall={y_fall:?} mid={y_mid:?} rec={y_rec:?}"
    );
    assert!(
        (y_rec - y_stand).abs() < Fx::ratio(1, 5),
        "recovered head height should match standing animation: rec={y_rec:?} stand={y_stand:?}"
    );
    assert!(fallen.state().ragdoll.is_active());
    assert!(mid_blend.state().ragdoll.is_blending());
    assert!(!recovered.state().ragdoll.is_active());
    assert!(!recovered.state().ragdoll.is_blending());

    // Determinism across fresh replay and mid-fall state serialization.
    let again = run_to(RagdollDemoConfig::default(), 170);
    assert_eq!(recovered.hash(), again.hash());
    let json = serde_json::to_string(fallen.state()).expect("serialize mid-fall");
    let decoded: samples::ragdoll_demo::RagdollDemoState =
        serde_json::from_str(&json).expect("deserialize mid-fall");
    assert_eq!(*fallen.state(), decoded);
}

#[test]
fn ragdoll_sample_partial_mode_runs_limp_arm_while_walking() {
    let cfg = RagdollDemoConfig {
        camera_angle: 0,
        partial_arm: true,
    };
    let s1 = run_to(cfg, 80);
    let s2 = run_to(cfg, 120);
    assert!(s1.state().ragdoll.is_active());
    assert!(
        s2.state().walk_z < s1.state().walk_z,
        "character keeps walking forward during partial arm ragdoll"
    );
    assert!(
        s1.state().head_world_y() > Fx::ratio(5, 4),
        "head stays upright while only the arm ragdolls: {:?}",
        s1.state().head_world_y()
    );
}

#[test]
fn ragdoll_sample_captures_from_several_angles() {
    if linterna::shapes_3d_here() == Shapes3d::Missing {
        return; // built without 3D
    }
    let mut shots = Screenshots::new().expect("headless gpu");
    let size = [320, 200];

    let capture = |shots: &mut Screenshots, angle: u8, ticks: u32| {
        let cfg = RagdollDemoConfig {
            camera_angle: angle,
            partial_arm: false,
        };
        shots.image(&run_to(cfg, ticks), size).expect("capture")
    };

    // Character tunic (warm crimson) and helmet (gold) have strong red over blue.
    let character_rows = |img: &render::readback::RgbaImage| {
        let rows: Vec<usize> = img
            .pixels
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, p)| i32::from(p[0]) > i32::from(p[2]) + 45)
            .map(|(i, _)| i / size[0] as usize)
            .collect();
        let avg_y = rows.iter().sum::<usize>() / rows.len().max(1);
        (rows.len(), avg_y)
    };

    let mut angle_shots = Vec::new();
    for angle in 0..4u8 {
        let stand = capture(&mut shots, angle, 20);
        let fall = capture(&mut shots, angle, 115);
        let rec = capture(&mut shots, angle, 170);
        let (stand_px, stand_y) = character_rows(&stand);
        let (fall_px, fall_y) = character_rows(&fall);
        let (rec_px, rec_y) = character_rows(&rec);

        assert!(
            stand_px >= 120 && fall_px >= 120 && rec_px >= 120,
            "angle {angle}: expected visible character pixels, got stand={stand_px} fall={fall_px} rec={rec_px}"
        );
        if angle < 3 {
            // Side and three-quarter cameras see the character drop lower on screen (larger row index).
            assert!(
                fall_y > stand_y + 4,
                "angle {angle}: fallen ragdoll should appear lower than standing: stand_y={stand_y} fall_y={fall_y}"
            );
            assert!(
                rec_y + 4 < fall_y,
                "angle {angle}: recovered character should rise back above fallen: rec_y={rec_y} fall_y={fall_y}"
            );
        }
        angle_shots.push(fall);
    }

    // Repeated capture is bit-identical and distinct angles produce distinct frames.
    let repeat = capture(&mut shots, 0, 115);
    assert_eq!(angle_shots[0].pixels, repeat.pixels);
    for i in 0..angle_shots.len() {
        for j in (i + 1)..angle_shots.len() {
            assert_ne!(
                angle_shots[i].pixels, angle_shots[j].pixels,
                "camera angles {i} and {j} should produce distinct captures"
            );
        }
    }
}
