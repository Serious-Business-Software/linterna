//! DG-8a: heat maps (contract rule 18; test 22's heat-map cases).

use fixed::StateHash;
use goals::file::HeatMapSpec;
use goals::heat::{HeatMap, ramp};
use goals::metrics::UNMAPPED;
use goals::record::RunRecord;
use serde_json::json;

/// A world position in whole units and 1/65536ths, as the records hold it.
fn at(x: i64, y: i64) -> [i64; 2] {
    [x, y]
}

/// Raw Q16.16: whole units plus 1/65536ths.
const fn u(whole: i64, frac: i64) -> i64 {
    whole * 65536 + frac
}

fn record(run: u32, positions: Vec<(u16, [i64; 2])>) -> RunRecord {
    RunRecord {
        candidate: 0,
        profile: 0,
        run,
        game_seed: 0,
        bot_seeds: vec![0],
        stopped_by: 0,
        ticks: 1,
        final_hash: StateHash { a: 0, b: 0 },
        metrics: vec![],
        positions,
        progress: None,
    }
}

fn spec(cell: &str, bounds: Option<[[&str; 2]; 2]>) -> HeatMapSpec {
    serde_json::from_value(
        json!({ "name": "deaths", "event": { "kind": "died" }, "cell": cell, "bounds": bounds }),
    )
    .unwrap()
}

#[test]
fn positions_are_binned_over_their_bounding_box() {
    let records = vec![
        record(
            0,
            vec![(0, at(u(0, 0), u(0, 0))), (1, at(u(9, 0), u(9, 0)))],
        ),
        record(1, vec![(0, at(u(0, 32768), u(0, 32768))), (0, UNMAPPED)]),
        record(
            2,
            vec![(0, at(u(1, 0), u(0, 0))), (0, at(u(2, 32768), u(1, 49152)))],
        ),
    ];
    let map = HeatMap::build(&spec("1", None), 0, &records).unwrap();
    assert_eq!((map.columns, map.rows), (3, 2));
    assert_eq!(map.origin, ["0".to_string(), "0".to_string()]);
    // Rows run from the highest y (the image's top, since world y grows up) to the lowest.
    assert_eq!(map.counts, vec![0, 0, 1, 2, 1, 0]);
    assert_eq!(
        (map.max, map.total, map.unmapped, map.outside),
        (2, 4, 1, 0)
    );
    // Order does not matter.
    let mut reversed = records.clone();
    reversed.reverse();
    assert_eq!(HeatMap::build(&spec("1", None), 0, &reversed).unwrap(), map);
    let v = serde_json::to_value(&map).unwrap();
    for key in [
        "name", "cell", "origin", "columns", "rows", "counts", "max", "total", "unmapped",
        "outside",
    ] {
        assert!(v.get(key).is_some(), "{key}");
    }
    // The bounding box's origin is printed exactly.
    let shifted = vec![record(0, vec![(0, at(u(-3, 16384), u(5, 1)))])];
    let one = HeatMap::build(&spec("1", None), 0, &shifted).unwrap();
    assert_eq!(
        one.origin,
        ["-2.75".to_string(), "5.0000152587890625".to_string()]
    );
    assert_eq!((one.columns, one.rows, one.counts.clone()), (1, 1, vec![1]));
    // A map with no mapped positions has no cells.
    let none = HeatMap::build(&spec("1", None), 0, &[record(0, vec![(0, UNMAPPED)])]).unwrap();
    assert_eq!(
        (none.columns, none.rows, none.counts.len(), none.unmapped),
        (0, 0, 0, 1)
    );
}

#[test]
fn bounds_and_decimal_cells_are_exact() {
    let records = vec![record(
        0,
        vec![
            (0, at(u(0, -16384), u(0, 6554))), // (-0.25, 0.1000061): column 3, y cell 4
            (0, at(u(0, 13107), u(0, 0))),     // (0.19999695, 0): column 4 with cell 0.25
            (0, at(u(1, 0), u(0, 0))),         // x = 1 is outside the half-open bounds
            (0, at(u(-1, 0), u(-1, 0))),       // the corner cell
        ],
    )];
    let map = HeatMap::build(&spec("0.25", Some([["-1", "-1"], ["1", "1"]])), 0, &records).unwrap();
    assert_eq!((map.columns, map.rows, map.outside), (8, 8, 1));
    let cell = |col: u32, y: u32| map.counts[((map.rows - 1 - y) * map.columns + col) as usize];
    assert_eq!((cell(3, 4), cell(4, 4), cell(0, 0)), (1, 1, 1));
    assert_eq!(map.total, 3);
    // A cell of 0.1 is exact where binary fractions are not: 0.19999695 is in cell 1, not 2.
    let tenth = vec![record(
        0,
        vec![(0, at(u(0, 0), u(0, 0))), (0, at(u(0, 13107), u(0, 0)))],
    )];
    let map = HeatMap::build(&spec("0.1", None), 0, &tenth).unwrap();
    assert_eq!((map.columns, map.counts.clone()), (2, vec![1, 1]));
    // Bounds whose span is not a whole number of cells end with a partial cell.
    let map = HeatMap::build(&spec("0.3", Some([["0", "0"], ["1", "0.5"]])), 0, &tenth).unwrap();
    assert_eq!((map.columns, map.rows), (4, 2));
}

#[test]
fn the_png_has_one_block_per_cell_on_an_integer_ramp() {
    assert_eq!(ramp(0, 5), [0, 0, 0, 0]);
    assert_eq!(ramp(5, 5), [255, 255, 0, 255]);
    assert_eq!(ramp(1, 5), [1, 0, 254, 255]);
    assert_eq!(ramp(3, 5), [128, 64, 127, 255]);
    assert_eq!(ramp(1, 1), [255, 255, 0, 255]);
    let records = vec![
        record(
            0,
            vec![(0, at(u(0, 0), u(0, 0))), (0, at(u(0, 0), u(0, 0)))],
        ),
        record(1, vec![(0, at(u(2, 0), u(1, 0)))]),
    ];
    let map = HeatMap::build(&spec("1", None), 0, &records).unwrap();
    assert_eq!(
        (map.columns, map.rows, map.counts.clone()),
        (3, 2, vec![0, 0, 1, 2, 0, 0])
    );
    let bytes = map.png().unwrap();
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes.clone()));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type),
        (12, 8, png::ColorType::Rgba)
    );
    let pixel =
        |x: usize, y: usize| -> [u8; 4] { pixels[(y * 12 + x) * 4..][..4].try_into().unwrap() };
    for (dx, dy) in [(0, 0), (3, 3), (1, 2)] {
        assert_eq!(pixel(8 + dx, dy), ramp(1, 2), "the top right cell");
        assert_eq!(pixel(dx, 4 + dy), ramp(2, 2), "the bottom left cell");
        assert_eq!(
            pixel(4 + dx, dy),
            [0, 0, 0, 0],
            "an empty cell is transparent"
        );
    }
    assert_eq!(
        map.png().unwrap(),
        bytes,
        "the same map gives the same bytes"
    );
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("goals_heat");
    std::fs::create_dir_all(&dir).unwrap();
    let (json_path, png_path) = map.write(&dir).unwrap();
    assert_eq!(
        (
            json_path.file_name().unwrap(),
            png_path.file_name().unwrap()
        ),
        ("heat-deaths.json".as_ref(), "heat-deaths.png".as_ref())
    );
    assert_eq!(std::fs::read(png_path).unwrap(), bytes);
    let back: HeatMap = serde_json::from_str(&std::fs::read_to_string(json_path).unwrap()).unwrap();
    assert_eq!(back, map);
}
