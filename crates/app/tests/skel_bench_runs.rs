//! `linterna skel-bench` (skeletal animation contract, rule 33; test 31): the bench runs for 10 iterations and
//! prints every figure's name, on a character of rule 33's size.

use app::cli::{Subcommands, Tool};
use app::skel_bench::{character, report};
use clap::Parser;

#[test]
fn the_bench_runs_and_prints_every_figure() {
    let text = report(10);
    for name in [
        "bones",
        "meshes",
        "vertices_per_mesh",
        "tracks",
        "iterations",
        "pose_geometry_us",
        "update_us",
        "skeleton_bytes",
        "track_entry_bytes",
        "saturations",
    ] {
        let line = text.lines().find(|l| l.split(' ').next() == Some(name));
        let value = line
            .and_then(|l| l.split(' ').nth(1))
            .unwrap_or_else(|| panic!("{name}: {text}"));
        assert!(value.parse::<f64>().is_ok(), "{name}: {value}");
    }
    assert!(
        text.contains("iterations 10\n")
            && text.contains("bones 41\n")
            && text.contains("meshes 4\n"),
        "{text}"
    );
    let data = character();
    let mesh_vertices: Vec<usize> = data.skins[0]
        .attachments
        .values()
        .map(|a| match a {
            skel::Attachment::Mesh { vertices, .. } => vertices.len(),
            _ => 0,
        })
        .collect();
    assert_eq!(mesh_vertices, [200; 4]);
    let Subcommands::SkelBench(args) = Tool::try_parse_from(["linterna", "skel-bench"])
        .expect("parses")
        .command
    else {
        panic!("not skel-bench");
    };
    assert_eq!(args.iterations, 10_000);
}
