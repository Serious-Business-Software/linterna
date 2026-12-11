//! Test 50 (shapes and maps contract, fixed rule 9): `cargo xtask import-map` writes the same
//! bytes on every run and for shuffled but equal GeoJSON and Overpass inputs, reads decimal and
//! exponent arguments exactly, and its base files load back into the bases `build` makes.

use std::path::{Path, PathBuf};

use clap::Parser;
use fixed::{Fx, WorldPos};
use world::import::*;
use xtask::import_map::{ImportMapArgs, run};

fn scratch(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("linterna-import-map-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const RULES: &str = r#"{"rules": [
    {"when": {"building": "*"}, "kinds": ["Area"], "shape": [1, 1, 0], "tile": [{"id": 1, "solid": true, "opaque": false}, 0]},
    {"when": {"highway": "*"}, "kinds": ["Line"], "shape": [2, 0, 0], "tile": [{"id": 2, "solid": false, "opaque": false}, 131072]},
    {"when": {"amenity": "*"}, "kinds": ["Point"], "shape": [3, 0, 0]}
]}"#;

/// GeoJSON features (lon, lat) near 51.5, -0.1, in the given order.
fn geojson(order: &[usize]) -> String {
    let features = [
        r#"{"type": "Feature", "id": 1, "properties": {"building": "yes"}, "geometry": {"type": "Polygon", "coordinates": [[[-0.1, 51.5], [-0.0999, 51.5], [-0.0999, 51.5001], [-0.1, 51.5001], [-0.1, 51.5]]]}}"#,
        r#"{"type": "Feature", "id": "road", "properties": {"highway": "residential"}, "geometry": {"type": "LineString", "coordinates": [[-0.1002, 51.4998], [-0.0998, 51.4999], [-0.0995, 51.5003]]}}"#,
        r#"{"type": "Feature", "properties": {"amenity": "bench"}, "geometry": {"type": "Point", "coordinates": [-0.09995, 51.50005]}}"#,
        r#"{"type": "Feature", "properties": {"name": "nothing"}, "geometry": {"type": "Point", "coordinates": [-0.1, 51.5]}}"#,
    ];
    let picked: Vec<&str> = order.iter().map(|&i| features[i]).collect();
    format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        picked.join(",")
    )
}

fn overpass(order: &[usize]) -> String {
    let elements = [
        r#"{"type": "node", "id": 1, "lat": 51.5, "lon": -0.1}"#,
        r#"{"type": "node", "id": 2, "lat": 51.5, "lon": -0.0999}"#,
        r#"{"type": "node", "id": 3, "lat": 51.5001, "lon": -0.0999}"#,
        r#"{"type": "node", "id": 4, "lat": 51.5001, "lon": -0.1, "tags": {"amenity": "bench"}}"#,
        r#"{"type": "way", "id": 10, "nodes": [1, 2, 3, 4, 1], "tags": {"building": "yes"}}"#,
        r#"{"type": "way", "id": 11, "nodes": [1, 3], "tags": {"highway": "path"}}"#,
    ];
    let picked: Vec<&str> = order.iter().map(|&i| elements[i]).collect();
    format!(r#"{{"elements": [{}]}}"#, picked.join(","))
}

fn import(dir: &Path, name: &str, format: &str, input: &str, extra: &[&str]) -> [String; 4] {
    let (input_path, rules_path, out) = (
        dir.join(format!("{name}.json")),
        dir.join("rules.json"),
        dir.join(name),
    );
    std::fs::write(&input_path, input).unwrap();
    std::fs::write(&rules_path, RULES).unwrap();
    let mut argv = vec![
        "import-map",
        "--format",
        format,
        "--rules",
        rules_path.to_str().unwrap(),
    ];
    argv.extend([
        "--in",
        input_path.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    argv.extend(extra);
    run(&ImportMapArgs::try_parse_from(argv).unwrap()).unwrap();
    [
        "shapes.base.json",
        "tiles.base.json",
        "points.json",
        "report.txt",
    ]
    .map(|file| std::fs::read_to_string(out.join(file)).unwrap())
}

#[test]
fn import_map_writes_identical_bytes() {
    let dir = scratch("bytes");
    let local = [
        "--origin",
        "51.5,-0.1",
        "--units-per-meter",
        "2",
        "--world-origin=-1e1,2.5",
    ];
    let first = import(&dir, "a", "geojson", &geojson(&[0, 1, 2, 3]), &local);
    assert_eq!(
        import(&dir, "b", "geojson", &geojson(&[0, 1, 2, 3]), &local),
        first
    );
    assert_eq!(
        import(&dir, "c", "geojson", &geojson(&[3, 1, 2, 0]), &local),
        first
    );
    // The same values written as exponents.
    let exponents = [
        "--origin",
        "5.15e1,-1E-1",
        "--units-per-meter",
        "20e-1",
        "--world-origin",
        "-10,25e-1",
    ];
    assert_eq!(
        import(&dir, "d", "geojson", &geojson(&[2, 0, 3, 1]), &exponents),
        first
    );
    assert!(first[0].len() > 10 && first[1].len() > 10, "{first:?}");
    assert!(
        first[3].contains("matched rule 0: 1") && first[3].contains("skipped unmatched: 1"),
        "{}",
        first[3]
    );

    let over = import(
        &dir,
        "e",
        "overpass",
        &overpass(&[0, 1, 2, 3, 4, 5]),
        &local,
    );
    assert_eq!(
        import(
            &dir,
            "f",
            "overpass",
            &overpass(&[5, 3, 1, 4, 0, 2]),
            &local
        ),
        over
    );
    let planar = [
        "--planar",
        "5712345.6,530000",
        "--units-per-meter",
        "0.30000001",
    ];
    let grid = import(
        &dir,
        "g",
        "overpass",
        &overpass(&[0, 1, 2, 3, 4, 5]),
        &planar,
    );
    assert_eq!(
        import(
            &dir,
            "h",
            "overpass",
            &overpass(&[4, 2, 0, 5, 3, 1]),
            &planar
        ),
        grid
    );

    // Arguments are exact decimals: 0.30000001 rounds to 0.3 at seven fractional digits,
    // then to the nearest Q16.16 raw unit, 19661.
    let projection =
        projection_args(None, Some("5712345.6,530000"), Some("0.30000001"), None).unwrap();
    assert_eq!(
        projection,
        Projection::Planar {
            origin: GeoCoord {
                lat_e7: 57_123_456_000_000,
                lon_e7: 5_300_000_000_000
            },
            world_origin: WorldPos::default(),
            units_per_meter: Fx(19661),
        }
    );
    assert!(projection_args(Some("1,2"), Some("3,4"), None, None).is_err());
    assert!(projection_args(Some("1;2"), None, None, None).is_err());
    assert!(projection_args(Some("1,2"), None, Some("0"), None).is_err());

    // The base files load back into exactly the bases `build` makes.
    let projection = projection_args(Some("51.5,-0.1"), None, Some("2"), Some("-10,2.5")).unwrap();
    let (features, _) = parse_geojson(&geojson(&[0, 1, 2, 3])).unwrap();
    let rules: GeoRules = serde_json::from_str(RULES).unwrap();
    let built = build(&features, &projection, &rules).unwrap();
    assert_eq!(load_shape_base(&first[0]).unwrap(), built.shapes);
    assert_eq!(load_tile_base(&first[1]).unwrap(), built.tiles);
    let _ = std::fs::remove_dir_all(&dir);
}
