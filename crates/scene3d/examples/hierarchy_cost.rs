//! Draw traversal with and without renderable nodes and moving parents.
use game::d3::DrawList3d;
use scene3d::*;
use std::{hint::black_box, time::Instant};
fn main() {
    for (depth, visible, moving) in [
        (1, true, false),
        (8, true, false),
        (64, false, false),
        (64, true, false),
        (64, true, true),
    ] {
        let mut scene = Scene3d::default();
        let mut last = None;
        for i in 0..1024 {
            let t = Transform3d::default();
            let id = if i % depth == 0 {
                scene.spawn(i.to_string(), t)
            } else {
                scene.spawn_child(last.unwrap(), i.to_string(), t)
            }
            .unwrap();
            last = Some(id);
            if visible {
                scene
                    .set_meta(
                        id,
                        NodeMeta {
                            payload: Some(NodePayload::Primitive {
                                shape: PrimitiveKind::Box,
                                size: None,
                            }),
                            material: None,
                            collider: None,
                        },
                    )
                    .unwrap();
            }
        }
        let root = scene.node_by_name("0").unwrap();
        let mut samples = [0u128; 15];
        for (i, t) in samples.iter_mut().enumerate() {
            let start = Instant::now();
            if moving {
                let mut transform = Transform3d::default();
                transform.pos.x = fixed::Fx::from_int(i as i32);
                scene.set_transform(root, transform).unwrap();
            }
            let mut out = DrawList3d::default();
            black_box(&scene).draw(&mut out);
            black_box(out);
            *t = start.elapsed().as_nanos();
        }
        samples.sort_unstable();
        println!(
            "depth {depth} visible {visible} moving {moving} {} ns",
            samples[7]
        );
    }
}
