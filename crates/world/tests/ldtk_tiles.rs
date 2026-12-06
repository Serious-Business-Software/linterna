use world::TileCoord;
use world::import::{LdtkLayerKind, LdtkProject, TileTransform};

fn project() -> LdtkProject {
    LdtkProject::from_json(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/ldtk_project.ldtk.json"
        ))
        .unwrap(),
    )
    .unwrap()
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

#[test]
fn tiles_and_auto_layers_combine_with_flip_flags() {
    let project = project();
    let tiles = &project.levels[0].layers[1];
    assert_eq!(tiles.kind, LdtkLayerKind::Tiles);
    assert_eq!(tiles.tiles.get(at(0, 0)).id, 1);
    assert_eq!(tiles.tiles.get(at(1, 1)).id, 2);
    assert_eq!(tiles.transforms.get(&at(0, 0)), Some(&TileTransform::NONE));
    assert_eq!(
        tiles.transforms.get(&at(1, 1)),
        Some(&TileTransform {
            flip_x: true,
            flip_y: true,
            diagonal: false,
        })
    );
    let auto = &project.levels[0].layers[2];
    assert_eq!(auto.kind, LdtkLayerKind::AutoLayer);
    assert_eq!(auto.tiles.get(at(0, 1)).id, 3);
    assert_eq!(
        auto.transforms.get(&at(0, 1)),
        Some(&TileTransform {
            diagonal: true,
            ..TileTransform::NONE
        })
    );
}
