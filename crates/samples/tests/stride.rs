//! Headless 3D locomotion sample: 1D/2D blend spaces, phase sync, root motion, foot-slide numbers and captures.

use linterna::d3::Shapes3d;
use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use samples::stride::{HERO_DRAW_ID, Stride, StrideState};

fn run_to(ticks: u32) -> Session<Stride> {
    let mut session = Session::<Stride>::new((), 7, 60).expect("init Stride");
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session
}

#[test]
fn stride_sample_transitions_moves_via_root_motion_and_minimizes_foot_slide() {
    let mut s1 = Session::<Stride>::new((), 7, 60).expect("init Stride");
    let mut s2 = Session::<Stride>::new((), 7, 60).expect("init Stride 2");
    assert_eq!(s1.state().state_name(), "idle");

    let mut saw_1d = false;
    let mut saw_2d = false;
    let mut prev_l: Option<Vec3Fx> = None;
    let mut prev_r: Option<Vec3Fx> = None;
    let mut max_slide = Fx::ZERO;
    let mut sum_slide = Fx::ZERO;
    let mut planted_ticks = 0u32;

    for t in 0..340u32 {
        let h1 = s1.step(&Inputs::default());
        let h2 = s2.step(&Inputs::default());
        assert_eq!(h1, h2, "deterministic replay hash parity at tick {t}");

        let st = s1.state();
        if st.state_name() == "loco_1d" {
            saw_1d = true;
        }
        if st.state_name() == "loco_2d" {
            saw_2d = true;
        }

        // During steady 1D 50/50 walk/run blend (ticks 32..118), measure planted foot slide in world space.
        if (32..118).contains(&t) {
            let (fl, fr) = st.foot_world_positions();
            let check = |foot: Vec3Fx,
                         prev: &mut Option<Vec3Fx>,
                         max_s: &mut Fx,
                         sum_s: &mut Fx,
                         n: &mut u32| {
                if foot.y <= Fx::ratio(8, 1000) {
                    if let Some(p) = *prev {
                        let d = Vec3Fx::new(foot.x - p.x, Fx::ZERO, foot.z - p.z).length();
                        *max_s = (*max_s).max(d);
                        *sum_s = sum_s.add_sat(d);
                        *n += 1;
                    }
                    *prev = Some(foot);
                } else {
                    *prev = None;
                }
            };
            check(
                fl,
                &mut prev_l,
                &mut max_slide,
                &mut sum_slide,
                &mut planted_ticks,
            );
            check(
                fr,
                &mut prev_r,
                &mut max_slide,
                &mut sum_slide,
                &mut planted_ticks,
            );
        } else {
            prev_l = None;
            prev_r = None;
        }
    }

    assert!(saw_1d, "showcase should enter 1D walk/run blend state");
    assert!(saw_2d, "showcase should enter 2D directional strafe state");
    assert_eq!(
        s1.state().state_name(),
        "idle",
        "showcase should return cleanly to idle"
    );
    assert!(
        s1.state().footsteps >= 6,
        "expected >= 6 footstep events, got {}",
        s1.state().footsteps
    );

    // Character moved forward (-Z) and right (+X) strictly via extracted root motion.
    let travel = WorldPos3::ORIGIN.delta_to(s1.state().root.pos);
    assert!(
        travel.z <= Fx::from_int(-4),
        "expected significant forward root motion (-Z), got {travel:?}"
    );
    assert!(
        travel.x >= Fx::ONE,
        "expected significant right strafe root motion (+X), got {travel:?}"
    );

    // Quantitative foot-sliding check on live hero_actor sample.
    assert!(
        planted_ticks >= 40,
        "expected >= 40 planted foot samples, got {planted_ticks}"
    );
    let mean_slide = Fx(sum_slide.0 / planted_ticks as i32);
    assert!(
        max_slide <= Fx::ratio(20, 1000),
        "max per-tick foot slide too large: {max_slide:?} (mean {mean_slide:?})"
    );
    assert!(
        mean_slide <= Fx::ratio(6, 1000),
        "mean per-tick foot slide too large: {mean_slide:?}"
    );

    // Serde round-trip of game state preserves hash.
    let json = serde_json::to_vec(s1.state()).expect("serialize StrideState");
    let decoded: StrideState = serde_json::from_slice(&json).expect("deserialize StrideState");
    assert_eq!(&decoded, s1.state());
}

#[test]
fn stride_sample_headless_captures_show_hero_moving_across_arena() {
    let s_idle = run_to(10);
    let s_blend = run_to(90);
    let s_strafe = run_to(260);

    // Verify draw list always emits our skinned HERO_ACTOR even without GPU 3D enabled.
    let mut dl = DrawList3d::new();
    Stride::draw_3d(s_blend.state(), &mut dl);
    let hero_drawn = dl
        .items()
        .iter()
        .any(|(id, _, item)| *id == HERO_DRAW_ID && matches!(item, DrawItem3d::SkinnedMesh { .. }));
    assert!(hero_drawn, "Stride draws skinned HERO_ACTOR");

    if linterna::shapes_3d_here() == Shapes3d::Missing {
        return; // built without 3D renderer
    }

    let mut shots = Screenshots::new().expect("headless screenshots");
    let img_idle = shots.image(&s_idle, [480, 300]).expect("capture idle");
    let img_blend = shots.image(&s_blend, [480, 300]).expect("capture 1d blend");
    let img_strafe = shots
        .image(&s_strafe, [480, 300])
        .expect("capture 2d strafe");
    let img_again = shots.image(&s_blend, [480, 300]).expect("repeat capture");

    assert_eq!(
        img_blend.pixels, img_again.pixels,
        "headless 3D capture must be bit-identical on repeat"
    );
    assert_ne!(
        img_idle.pixels, img_blend.pixels,
        "hero moves and animates between idle and 1D blend"
    );
    assert_ne!(
        img_blend.pixels, img_strafe.pixels,
        "hero moves diagonally and salutes between 1D blend and 2D strafe"
    );

    let diff_pixels = img_idle
        .pixels
        .chunks_exact(4)
        .zip(img_strafe.pixels.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        diff_pixels > 400,
        "expected visible motion across arena (>400 changed pixels), got {diff_pixels}"
    );
}
