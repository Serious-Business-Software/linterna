//! Verifies the blend space and animation graph guide section in `docs/site/3d/models-and-animation.md`.

use assets3d::{RawClipAsset3d, RawEvent3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use skel3d::{AnimGraph3d, AnimNodeId, AnimParams3d, BoneData3d, SkeletonData3d};
use std::path::Path;

fn doc_rig() -> SkeletonData3d {
    let rig = SkeletonData3d::new(vec![BoneData3d {
        name: "pelvis".into(),
        parent: None,
        rest_pos: Vec3Fx::ZERO,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    }])
    .expect("rig");
    let mk = |name: &str, dur: u64, dz: Fx| RawClipAsset3d {
        name: name.into(),
        duration_us: dur,
        tracks: vec![RawTrack3d {
            joint: 0,
            interp: RawInterp3d::Linear,
            times_us: vec![0, dur],
            values: RawTrackKind3d::Translation(vec![
                Vec3Fx::ZERO,
                Vec3Fx::new(Fx::ZERO, Fx::ZERO, dz),
            ]),
            tangents: None,
        }],
        events: vec![
            RawEvent3d {
                time_us: 0,
                name: "left_foot".into(),
            },
            RawEvent3d {
                time_us: dur / 2,
                name: "right_foot".into(),
            },
        ],
    };
    rig.with_clips(vec![
        mk("idle", 1_000_000, Fx::ZERO),
        mk("walk", 1_000_000, Fx::ratio(-8, 10)),
        mk("run", 600_000, Fx::ratio(-12, 10)),
    ])
    .expect("clips")
}

#[test]
fn blend_spaces_guide_section_and_json_graph_parse_and_run() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/site/3d/models-and-animation.md");
    let page = std::fs::read_to_string(&path).expect("read models-and-animation.md");
    let heading = "## Blend spaces, root motion and animation graphs";
    let start = page
        .find(heading)
        .expect("guide page must contain the blend spaces section");
    let section = &page[start..];
    let after = section[heading.len()..]
        .find("\n## ")
        .map_or(section, |i| &section[..heading.len() + i]);

    let json = after
        .split("```json\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .expect("guide section must include a JSON AnimGraph3d example");

    let graph: AnimGraph3d = serde_json::from_str(json).expect("valid AnimGraph3d JSON");
    let rig = doc_rig();
    let ctrl = graph.compile(&rig).expect("compile guide graph");
    let mut state = ctrl.start();
    let mut params = AnimParams3d::new(&graph);
    let speed = graph.param_id("speed").expect("speed param");
    let mut events = Vec::new();

    assert_eq!(state.state(), AnimNodeId(0));
    params.set(speed, Fx::ratio(14, 10));
    let mut total_z = Fx::ZERO;
    for _ in 0..30 {
        let rm = state.step(&ctrl, &rig, &mut params, 60, &mut events);
        total_z = total_z.add_sat(rm.delta_pos.z);
    }
    assert_eq!(state.state(), AnimNodeId(1));
    assert!(
        total_z < Fx::ratio(-3, 10),
        "guide graph should emit forward root motion, got {total_z:?}"
    );
}
