//! `"gloss": true` keeps the roughness and metal that some `.ply` files have, each with its own splat.

use assets3d::{SplatCloudAsset3d, SplatShine3d};
use devtools::assets::{Packed, pack_game};
use devtools::splat_ply::read_shines;
use std::sync::atomic::{AtomicU32, Ordering};

const NAMES: &str =
    "x y z f_dc_0 f_dc_1 f_dc_2 opacity scale_0 scale_1 scale_2 rot_0 rot_1 rot_2 rot_3";

/// A file with some properties more, each with its type, and what follows the usual numbers of each splat.
fn ply(more: &[&str], rows: &[(String, String)]) -> String {
    let usual = NAMES.split(' ').map(|n| format!("property float {n}\n"));
    let more = more.iter().map(|n| format!("property {n}\n"));
    let properties: String = usual.chain(more).collect();
    let lines = rows.iter().map(|(usual, more)| format!("{usual} {more}\n"));
    let (count, rows) = (rows.len(), lines.collect::<String>());
    format!("ply\nformat ascii 1.0\nelement vertex {count}\n{properties}end_header\n{rows}")
}

fn plain(more: &str) -> (String, String) {
    ("0 0 0 0 0 0 9 -6 -3 -3 1 0 0 0".into(), more.into())
}

fn shines(more: &[&str], rows: &[&str]) -> (Vec<[f32; 2]>, Vec<String>) {
    let rows: Vec<_> = rows.iter().map(|r| plain(r)).collect();
    read_shines(ply(more, &rows).as_bytes()).unwrap()
}

const BOTH: [&str; 2] = ["float roughness", "double metallic"];

#[test]
fn numbers_from_0_to_1_are_taken_as_they_are() {
    let (found, notes) = shines(&BOTH, &["0.25 1", "1.0005 -0.0005", "nan inf"]);
    assert_eq!(found, [[0.25, 1.0], [1.0, 0.0], [1.0, 0.0]]);
    assert_eq!(notes, [""; 0]);
}

#[test]
fn trained_numbers_go_through_a_sigmoid_and_that_is_said() {
    let (found, notes) = shines(&BOTH, &["0 0.5", "-2 0", "nan 1"]);
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    assert!(
        near(found[0][0], 0.5) && near(found[1][0], 0.1192),
        "{found:?}"
    );
    // One without a number is matt, and metal is by itself.
    assert_eq!([found[2][0], found[0][1]], [1.0, 0.5]);
    assert!(
        notes.len() == 1 && notes[0].starts_with("roughness"),
        "{notes:?}"
    );
}

#[test]
fn a_file_can_have_only_one_of_them_but_not_none_or_bytes() {
    let (found, notes) = shines(&["float metallic"], &["1"]);
    assert_eq!(found, [[1.0, 1.0]]);
    assert!(notes[0].contains("no roughness"), "{notes:?}");
    let problem = |more: &[&str], row| {
        let file = ply(more, &[plain(row)]);
        read_shines(file.as_bytes()).unwrap_err().to_string()
    };
    assert!(problem(&[], "").contains("does not say how its splats shine"));
    assert!(problem(&["uchar roughness"], "200").contains("must be a float"));
}

fn pack(file: &str, gloss: &str) -> Packed {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("linterna_splat_gloss_{}_{n}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"scan\"\n").unwrap();
    std::fs::write(dir.join("a.ply"), file).unwrap();
    let manifest = format!(r#"{{ "splats": {{ "a": {{ "path": "a.ply", "up": "y"{gloss} }} }} }}"#);
    std::fs::write(dir.join("assets.json"), manifest).unwrap();
    let packed = pack_game(&dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    packed
}

#[test]
fn each_splat_keeps_its_own_however_they_are_sorted() {
    // Shuffled places and sizes, some too faint to keep, and one far away, so that the cloud has a gap.
    let row = |i: usize| {
        let mix = |k: usize| (i * k * 7_919 % 1_000) as f32 / 1_000.0;
        let x = if i == 77 { 9_000.0 } else { mix(13) };
        let opacity = if i % 9 == 4 { -20 } else { 9 };
        let red = (i % 200) as f32 / 255.0;
        let color = (red - 0.5) / 0.282_094_8;
        let [y, z, long] = [mix(29), mix(53), -5.0 + mix(31)];
        let usual = format!("{x} {y} {z} {color} 0 0 {opacity} -7 {long} -5 1 0 0 0");
        (usual, format!("{red} {}", 1.0 - red))
    };
    let file = ply(&BOTH, &(0..900).map(row).collect::<Vec<_>>());
    let made = pack(&file, r#", "gloss": true"#);
    let bytes = &made.splats[0].l3d;
    let cloud = SplatCloudAsset3d::decode(bytes).unwrap();
    let found = SplatShine3d::decode(bytes, cloud.splats.len()).unwrap();
    assert_eq!(found.len(), cloud.splats.len());
    let mut seen = 0;
    for (splat, shine) in cloud.splats.iter().zip(&found) {
        if splat.color[3] == 0 {
            assert_eq!([shine.rough, shine.metal], [255, 0]);
            continue;
        }
        seen += 1;
        assert!(
            splat.color[0].abs_diff(shine.rough) <= 1,
            "{splat:?} {shine:?}"
        );
        assert!(
            (255 - splat.color[0]).abs_diff(shine.metal) <= 1,
            "{shine:?}"
        );
    }
    assert_eq!(seen, 800);
    assert!(cloud.splats.len() > seen, "no gap, so it was not tried");
    // Without the setting the bytes are those of a file that says nothing.
    let without = pack(&file, "");
    let shorter = pack(
        &ply(
            &[],
            &(0..900)
                .map(|i| (row(i).0, String::new()))
                .collect::<Vec<_>>(),
        ),
        "",
    );
    assert!(without.splats == shorter.splats);
    assert!(without.splats[0].l3d.len() < bytes.len());
}
