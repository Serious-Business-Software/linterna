//! `linterna skel-bench` (skeletal animation contract, rule 33): times `Skeleton::advance` and `pose()` plus
//! `geometry()` on a character of rule 33's size (41 bones, 2 tracks, 4 weighted meshes of 200 vertices) and prints
//! the figures with the type sizes and the saturation count. The figures are targets the owner reads, not gate checks.

use fixed::Fx;
use serde_json::{Value, json};
use skel::state::Entry;
use skel::{Blend, Skeleton, SkeletonData, SkeletonId, TrackPlay};
use std::time::{Duration, Instant};

/// Bones in each of the four limbs, and vertices in each limb's mesh.
const LIMB: usize = 8;
const VERTICES: usize = 200;
const ONE: i64 = 65536;

/// The `skel-bench` options.
#[derive(clap::Args, Debug)]
pub struct SkelBenchArgs {
    /// Ticks to time.
    #[arg(long, default_value_t = 10_000, value_parser = clap::value_parser!(u32).range(1..))]
    pub iterations: u32,
}

fn bone(name: String, parent: Option<usize>, x: i64, rotation: i64) -> Value {
    let setup = json!({"x": x, "y": 0, "rotation": rotation, "scale_x": ONE, "scale_y": ONE, "shear_x": 0, "shear_y": 0});
    let mut b = json!({"name": name, "length": ONE, "setup": setup, "inherit": "normal"});
    if let Some(p) = parent {
        b["parent"] = json!(p);
    }
    b
}

/// Limb `l`'s mesh: a strip of 200 vertices along its bones, each weighted to the two nearest bones.
fn mesh(l: usize) -> Value {
    let first = 1 + LIMB + l * LIMB;
    let (mut uvs, mut vertices, mut triangles) = (Vec::new(), Vec::new(), Vec::new());
    for v in 0..VERTICES {
        let along = (v / 2) as i64;
        let side = if v % 2 == 0 { ONE / 4 } else { -ONE / 4 };
        let b = first + (v / 2) * LIMB / (VERTICES / 2);
        let w = ONE * (along % 13 + 1) / 16;
        vertices.push(json!([
            [b, along * ONE / 13, side, w],
            [(b + 1).min(first + LIMB - 1), 0, side, ONE - w]
        ]));
        uvs.push(json!([
            along * 65535 / (VERTICES as i64 / 2),
            (v % 2) * 65535
        ]));
        if v >= 2 {
            triangles.push(json!([v - 2, v - 1, v]));
        }
    }
    let color = json!({"r": 255, "g": 255, "b": 255, "a": 255});
    let m = json!({"sprite": "limb", "frame": 0, "uvs": uvs, "triangles": triangles, "vertices": {"weighted": vertices}, "hull": 0, "color": color});
    json!({"slot": l, "name": "limb", "attachment": {"mesh": m}})
}

fn rotate(bone: usize, degrees: i64) -> Value {
    let key = |t: i64, v: i64| json!({"time_us": t, "value": v * ONE});
    json!({"bone": {"bone": bone, "channel": "rotate", "keys": [key(0, degrees), key(500_000, -degrees), key(1_000_000, degrees)]}})
}

/// The bench character: a spine of eight bones under the root and four limbs of eight bones, each limb with one
/// weighted mesh; `walk` swings every limb bone and `aim` bends the spine.
pub fn character() -> SkeletonData {
    let mut bones = vec![bone("root".into(), None, 0, 0)];
    for i in 0..LIMB {
        bones.push(bone(
            format!("spine{i}"),
            Some(i),
            if i == 0 { 0 } else { ONE },
            if i == 0 { 90 * ONE } else { 0 },
        ));
    }
    for l in 0..4 {
        for i in 0..LIMB {
            let parent = if i == 0 { 1 + l * 2 } else { bones.len() - 1 };
            bones.push(bone(
                format!("limb{l}_{i}"),
                Some(parent),
                ONE,
                if i == 0 { -45 * ONE } else { 5 * ONE },
            ));
        }
    }
    let color = json!({"r": 255, "g": 255, "b": 255, "a": 255});
    let slots: Vec<Value> = (0..4)
        .map(|l| json!({"name": format!("limb{l}"), "bone": 1 + LIMB + l * LIMB, "color": color, "attachment": "limb"}))
        .collect();
    let walk: Vec<Value> = (1 + LIMB..bones.len()).map(|b| rotate(b, 20)).collect();
    let aim: Vec<Value> = (1..1 + LIMB).map(|b| rotate(b, 4)).collect();
    let file = json!({
        "version": 1, "name": "skel_bench", "bones": bones, "slots": slots,
        "skins": [{"name": "default", "attachments": (0..4).map(mesh).collect::<Vec<_>>()}],
        "animations": [
            {"name": "aim", "duration_us": 1_000_000, "timelines": aim},
            {"name": "walk", "duration_us": 1_000_000, "timelines": walk},
        ],
        "ik": [], "events": [],
    });
    SkeletonData::from_json(&file.to_string(), &|_| true).expect("the bench character is valid")
}

/// Runs the bench for `iterations` ticks and returns the report, one `name value` line per figure.
pub fn report(iterations: u32) -> String {
    let data = character();
    let facts = (data.bones.len(), data.skins[0].attachments.len());
    let id = SkeletonId::leak(data);
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let looping = TrackPlay {
        looping: true,
        ..TrackPlay::default()
    };
    sk.set(0, id.data().animation("walk").expect("walk"), looping);
    let layer = TrackPlay {
        weight: Fx(Fx::ONE.0 / 2),
        blend: Blend::Add,
        ..looping
    };
    sk.set(1, id.data().animation("aim").expect("aim"), layer);
    let (mut update, mut pose, mut saturations, mut fired) =
        (Duration::ZERO, Duration::ZERO, 0u64, Vec::new());
    for tick in 1..=iterations {
        let start = Instant::now();
        sk.advance(tick, &mut fired);
        update += start.elapsed();
        let start = Instant::now();
        let p = sk.pose();
        let geometry = p.geometry(&sk);
        pose += start.elapsed();
        saturations += u64::from(p.saturations);
        std::hint::black_box(geometry);
        fired.clear();
    }
    let per = |d: Duration| d.as_secs_f64() * 1e6 / f64::from(iterations);
    let mut out = format!(
        "bones {}\nmeshes {}\nvertices_per_mesh {VERTICES}\ntracks 2\n",
        facts.0, facts.1
    );
    out += &format!(
        "iterations {iterations}\npose_geometry_us {:.3}\nupdate_us {:.3}\n",
        per(pose),
        per(update)
    );
    out += &format!("skeleton_bytes {}\n", std::mem::size_of::<Skeleton>());
    out += &format!(
        "track_entry_bytes {}\nsaturations {saturations}\n",
        std::mem::size_of::<Entry>()
    );
    out
}

/// `linterna skel-bench`: prints [`report`].
pub fn run(args: SkelBenchArgs) -> anyhow::Result<()> {
    print!("{}", report(args.iterations));
    Ok(())
}
