//! LDtk `.ldtk` JSON import for embedded single-world or multi-level projects.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{ImportError, TileTransform};
use crate::{Chunk, ChunkCoord, TerrainId, Tile, TileCoord, TileMap};

/// One LDtk project with its levels in project order.
#[derive(Clone, Debug)]
pub struct LdtkProject {
    pub identifier: String,
    pub default_grid_size: u32,
    pub levels: Vec<LdtkLevel>,
}

/// One level and its world position.
#[derive(Clone, Debug)]
pub struct LdtkLevel {
    pub identifier: String,
    pub iid: String,
    pub uid: i32,
    pub world_x: i32,
    pub world_y: i32,
    pub width: u32,
    pub height: u32,
    pub layers: Vec<LdtkLayer>,
    pub neighbours: Vec<LdtkNeighbour>,
}

/// A level neighbour and the direction it lies in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LdtkNeighbour {
    pub identifier: String,
    pub level_iid: String,
    pub direction: String,
}

/// The LDtk layer kinds this importer understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LdtkLayerKind {
    IntGrid,
    Tiles,
    AutoLayer,
    Entities,
}

/// An IntGrid's nonzero cells.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LdtkIntGrid {
    pub width: u32,
    pub height: u32,
    pub values: BTreeMap<TileCoord, i32>,
}

/// One imported LDtk layer. Tile IDs reserve zero for empty, so LDtk tile index `n` is `n + 1`.
#[derive(Clone, Debug)]
pub struct LdtkLayer {
    pub identifier: String,
    pub kind: LdtkLayerKind,
    pub grid_size: u32,
    pub width: u32,
    pub height: u32,
    pub tileset_uid: Option<i32>,
    pub int_grid: Option<LdtkIntGrid>,
    pub tiles: TileMap,
    pub transforms: BTreeMap<TileCoord, TileTransform>,
}

impl LdtkIntGrid {
    /// Maps positive cell values to terrain IDs, leaving zero cells out.
    pub fn terrain_values(&self) -> BTreeMap<TileCoord, TerrainId> {
        self.values
            .iter()
            .filter_map(|(&coord, &value)| {
                u16::try_from(value)
                    .ok()
                    .filter(|&id| id != 0)
                    .map(|id| (coord, id))
            })
            .collect()
    }

    /// Writes a solid tile on every cell whose value is in `solid_values`.
    pub fn solid_tiles(&self, solid_values: &[i32]) -> TileMap {
        let mut map = TileMap::new(0, 0, empty_chunk);
        for (&coord, &value) in &self.values {
            if value > 0 && solid_values.contains(&value) {
                let id = u16::try_from(value).unwrap_or(1);
                map.set(
                    coord,
                    Tile {
                        id,
                        solid: true,
                        opaque: true,
                    },
                );
            }
        }
        map
    }
}

#[derive(Deserialize)]
struct RawProject {
    identifier: Option<String>,
    #[serde(rename = "defaultGridSize")]
    default_grid_size: Option<u32>,
    #[serde(default)]
    levels: Vec<RawLevel>,
}

#[derive(Deserialize)]
struct RawLevel {
    identifier: Option<String>,
    iid: Option<String>,
    uid: Option<i32>,
    #[serde(rename = "worldX")]
    world_x: Option<i32>,
    #[serde(rename = "worldY")]
    world_y: Option<i32>,
    #[serde(rename = "pxWid")]
    width: Option<u32>,
    #[serde(rename = "pxHei")]
    height: Option<u32>,
    #[serde(rename = "layerInstances", default)]
    layers: Vec<RawLayer>,
    #[serde(rename = "__neighbours", default)]
    neighbours: Vec<RawNeighbour>,
    #[serde(rename = "neighbours", default)]
    legacy_neighbours: Vec<RawNeighbour>,
}

#[derive(Deserialize)]
struct RawNeighbour {
    identifier: Option<String>,
    #[serde(rename = "levelIid")]
    level_iid: Option<String>,
    #[serde(rename = "dir")]
    direction: Option<String>,
}

#[derive(Deserialize)]
struct RawLayer {
    #[serde(rename = "__type")]
    kind: Option<String>,
    #[serde(rename = "__identifier")]
    identifier: Option<String>,
    #[serde(rename = "__gridSize")]
    grid_size: Option<u32>,
    #[serde(rename = "__cWid")]
    width: Option<u32>,
    #[serde(rename = "__cHei")]
    height: Option<u32>,
    #[serde(rename = "__tilesetDefUid")]
    tileset_uid: Option<i32>,
    #[serde(rename = "intGridCsv", default)]
    int_grid: Vec<i32>,
    #[serde(rename = "gridTiles", default)]
    grid_tiles: Vec<RawTile>,
    #[serde(rename = "autoLayerTiles", default)]
    auto_tiles: Vec<RawTile>,
}

#[derive(Deserialize)]
struct RawTile {
    px: Option<[i32; 2]>,
    t: Option<u32>,
    f: Option<u32>,
}

fn write_tiles(
    map: &mut TileMap,
    transforms: &mut BTreeMap<TileCoord, TileTransform>,
    raw: Vec<RawTile>,
    grid_size: u32,
    context: &str,
) -> Result<(), ImportError> {
    for tile in raw {
        let [px, py] = required(tile.px, context, "tile px")?;
        let index = required(tile.t, context, "tile id")?;
        let id = u16::try_from(index + 1)
            .map_err(|_| ImportError::new(context, "tile id does not fit in u16"))?;
        let flags = tile.f.unwrap_or(0);
        let transform = TileTransform {
            flip_x: flags & 1 != 0,
            flip_y: flags & 2 != 0,
            diagonal: flags & 4 != 0,
        };
        let coord = TileCoord {
            x: px.div_euclid(grid_size as i32),
            y: py.div_euclid(grid_size as i32),
        };
        map.set(coord, Tile { id, ..Tile::EMPTY });
        transforms.insert(coord, transform);
    }
    Ok(())
}

fn required<T>(value: Option<T>, context: &str, field: &str) -> Result<T, ImportError> {
    value.ok_or_else(|| ImportError::new(context, format!("missing {field}")))
}

fn empty_chunk(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

impl LdtkLayerKind {
    fn parse(kind: &str, context: &str) -> Result<Self, ImportError> {
        match kind {
            "IntGrid" => Ok(Self::IntGrid),
            "Tiles" => Ok(Self::Tiles),
            "AutoLayer" => Ok(Self::AutoLayer),
            "Entities" => Ok(Self::Entities),
            other => Err(ImportError::new(
                context,
                format!("unsupported layer type {other:?}"),
            )),
        }
    }
}

impl LdtkProject {
    /// Parses an `.ldtk` string with embedded levels.
    pub fn from_json(json: &str) -> Result<Self, ImportError> {
        let raw: RawProject = serde_json::from_str(json)
            .map_err(|error| ImportError::new("project", format!("malformed JSON: {error}")))?;
        let mut levels = Vec::new();
        for raw_level in raw.levels {
            let identifier = raw_level.identifier.unwrap_or_default();
            let context = format!("level {identifier:?}");
            let grid_size = raw.default_grid_size.unwrap_or(16);
            let mut layers = Vec::new();
            for raw_layer in raw_level.layers {
                let identifier = raw_layer.identifier.unwrap_or_default();
                let layer_context = format!("{context} layer {identifier:?}");
                let kind =
                    LdtkLayerKind::parse(raw_layer.kind.as_deref().unwrap_or(""), &layer_context)?;
                let layer_grid_size = raw_layer.grid_size.unwrap_or(grid_size);
                let width = required(raw_layer.width, &layer_context, "__cWid")?;
                let height = required(raw_layer.height, &layer_context, "__cHei")?;
                let mut map = TileMap::new(0, 0, empty_chunk);
                let mut transforms = BTreeMap::new();
                let int_grid = if kind == LdtkLayerKind::IntGrid {
                    let expected = u64::from(width) * u64::from(height);
                    if raw_layer.int_grid.len() as u64 != expected {
                        return Err(ImportError::new(
                            &layer_context,
                            format!(
                                "has {} IntGrid values, expected {expected}",
                                raw_layer.int_grid.len()
                            ),
                        ));
                    }
                    let mut values = BTreeMap::new();
                    for (index, value) in raw_layer.int_grid.into_iter().enumerate() {
                        if value != 0 {
                            let coord = TileCoord {
                                x: (index as u64 % u64::from(width)) as i32,
                                y: (index as u64 / u64::from(width)) as i32,
                            };
                            values.insert(coord, value);
                        }
                    }
                    Some(LdtkIntGrid {
                        width,
                        height,
                        values,
                    })
                } else {
                    None
                };
                write_tiles(
                    &mut map,
                    &mut transforms,
                    raw_layer.grid_tiles,
                    layer_grid_size,
                    &layer_context,
                )?;
                write_tiles(
                    &mut map,
                    &mut transforms,
                    raw_layer.auto_tiles,
                    layer_grid_size,
                    &layer_context,
                )?;
                layers.push(LdtkLayer {
                    identifier,
                    kind,
                    grid_size: layer_grid_size,
                    width,
                    height,
                    tileset_uid: raw_layer.tileset_uid,
                    int_grid,
                    tiles: map,
                    transforms,
                });
            }
            let mut neighbours = Vec::new();
            for neighbour in raw_level
                .neighbours
                .into_iter()
                .chain(raw_level.legacy_neighbours)
            {
                neighbours.push(LdtkNeighbour {
                    identifier: neighbour.identifier.unwrap_or_default(),
                    level_iid: neighbour.level_iid.unwrap_or_default(),
                    direction: neighbour.direction.unwrap_or_default(),
                });
            }
            levels.push(LdtkLevel {
                identifier,
                iid: raw_level.iid.unwrap_or_default(),
                uid: raw_level.uid.unwrap_or(0),
                world_x: raw_level.world_x.unwrap_or(0),
                world_y: raw_level.world_y.unwrap_or(0),
                width: raw_level.width.unwrap_or(0),
                height: raw_level.height.unwrap_or(0),
                layers,
                neighbours,
            });
        }
        Ok(Self {
            identifier: raw.identifier.unwrap_or_default(),
            default_grid_size: raw.default_grid_size.unwrap_or(16),
            levels,
        })
    }

    /// Reads an `.ldtk` file with embedded levels.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, ImportError> {
        let path = path.as_ref();
        let context = format!("project {}", path.display());
        let json = std::fs::read_to_string(path)
            .map_err(|error| ImportError::new(&context, format!("cannot read file: {error}")))?;
        Self::from_json(&json)
    }
}
