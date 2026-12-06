//! Tiled `.tmj` JSON import for orthogonal maps.

use serde::Deserialize;
use std::collections::BTreeMap;

use super::{ImportError, PropertyMap, TileTransform, parse_value};
use crate::{Chunk, ChunkCoord, Tile, TileCoord, TileMap};

/// A tileset referenced by a Tiled map, with the `first_gid` that selects it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TiledTileset {
    pub first_gid: u32,
    pub name: String,
    pub tile_width: u32,
    pub tile_height: u32,
    pub tile_count: u32,
    pub columns: u32,
    pub properties: PropertyMap,
}

/// One imported tile layer. Engine tile IDs reserve zero for empty, so a tileset's local tile
/// index `n` is written as `n + 1`.
#[derive(Clone, Debug)]
pub struct TiledLayer {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub infinite: bool,
    pub properties: PropertyMap,
    pub tiles: TileMap,
    pub transforms: BTreeMap<TileCoord, TileTransform>,
}

/// The parsed parts of a Tiled map.
#[derive(Clone, Debug)]
pub struct TiledMap {
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    pub properties: PropertyMap,
    pub layers: Vec<TiledLayer>,
    pub tilesets: Vec<TiledTileset>,
}

#[derive(Deserialize)]
struct RawMap {
    width: Option<u32>,
    height: Option<u32>,
    tilewidth: Option<u32>,
    tileheight: Option<u32>,
    orientation: Option<String>,
    #[serde(default)]
    layers: Vec<RawLayer>,
    #[serde(default)]
    tilesets: Vec<RawTileset>,
    #[serde(default)]
    properties: Vec<RawProperty>,
}

#[derive(Deserialize)]
struct RawLayer {
    #[serde(rename = "type")]
    kind: String,
    name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    x: Option<i64>,
    y: Option<i64>,
    #[serde(default)]
    data: Vec<u32>,
    #[serde(default)]
    chunks: Vec<RawChunk>,
    #[serde(default)]
    properties: Vec<RawProperty>,
}

#[derive(Deserialize)]
struct RawChunk {
    width: Option<u32>,
    height: Option<u32>,
    x: Option<i64>,
    y: Option<i64>,
    #[serde(default)]
    data: Vec<u32>,
}

#[derive(Deserialize)]
struct RawTileset {
    firstgid: Option<u32>,
    name: Option<String>,
    tilewidth: Option<u32>,
    tileheight: Option<u32>,
    tilecount: Option<u32>,
    columns: Option<u32>,
    #[serde(default)]
    properties: Vec<RawProperty>,
}

#[derive(Deserialize)]
struct RawProperty {
    name: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    value: serde_json::Value,
}

fn parse_properties(raw: Vec<RawProperty>, context: &str) -> Result<PropertyMap, ImportError> {
    let mut out = BTreeMap::new();
    for property in raw {
        let value = parse_value(property.kind.as_deref().unwrap_or(""), &property.value).map_err(
            |message| ImportError::new(format!("{context} property {:?}", property.name), message),
        )?;
        out.insert(property.name, value);
    }
    Ok(out)
}

fn required<T>(value: Option<T>, context: &str, field: &str) -> Result<T, ImportError> {
    value.ok_or_else(|| ImportError::new(context, format!("missing {field}")))
}

fn add(a: i64, b: i64, context: &str) -> Result<i32, ImportError> {
    i32::try_from(a + b).map_err(|_| {
        ImportError::new(
            context,
            format!("tile coordinate {a} + {b} is out of range"),
        )
    })
}

fn empty_chunk(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

impl TiledMap {
    /// Parses a `.tmj` string with embedded tilesets.
    pub fn from_json(json: &str) -> Result<Self, ImportError> {
        Self::parse(json)
    }

    fn parse(json: &str) -> Result<Self, ImportError> {
        let raw: RawMap = serde_json::from_str(json)
            .map_err(|error| ImportError::new("map", format!("malformed JSON: {error}")))?;
        let orientation = raw.orientation.as_deref().unwrap_or("orthogonal");
        if orientation != "orthogonal" {
            return Err(ImportError::new(
                "map",
                format!("unsupported orientation {orientation:?}"),
            ));
        }
        let tile_width = required(raw.tilewidth, "map", "tilewidth")?;
        let tile_height = required(raw.tileheight, "map", "tileheight")?;
        if tile_width == 0 || tile_height == 0 {
            return Err(ImportError::new("map", "tile dimensions must be positive"));
        }
        let properties = parse_properties(raw.properties, "map")?;
        let mut tilesets = Vec::with_capacity(raw.tilesets.len());
        for reference in raw.tilesets {
            let first_gid = required(reference.firstgid, "tileset", "firstgid")?;
            let name = reference.name.unwrap_or_default();
            tilesets.push(TiledTileset {
                first_gid,
                name,
                tile_width: required(reference.tilewidth, "tileset", "tilewidth")?,
                tile_height: required(reference.tileheight, "tileset", "tileheight")?,
                tile_count: reference.tilecount.unwrap_or(0),
                columns: reference.columns.unwrap_or(0),
                properties: parse_properties(reference.properties, "tileset")?,
            });
        }
        tilesets.sort_by_key(|tileset| tileset.first_gid);

        let mut layers = Vec::new();
        for raw_layer in raw.layers {
            let name = raw_layer.name.clone().unwrap_or_default();
            if raw_layer.kind != "tilelayer" {
                return Err(ImportError::new(
                    format!("layer {name:?}"),
                    format!("unsupported layer type {:?}", raw_layer.kind),
                ));
            }
            let context = format!("layer {name:?}");
            let infinite = !raw_layer.chunks.is_empty();
            let mut map = TileMap::new(0, 0, empty_chunk);
            let mut transforms = BTreeMap::new();
            let mut write = |x: i64, y: i64, gid: u32| -> Result<(), ImportError> {
                if gid == 0 {
                    return Ok(());
                }
                let (gid, transform) = TileTransform::from_gid(gid);
                let tileset = tilesets
                    .iter()
                    .rev()
                    .find(|tileset| tileset.first_gid <= gid)
                    .ok_or_else(|| {
                        ImportError::new(&context, format!("tile gid {gid} has no tileset"))
                    })?;
                let local = gid - tileset.first_gid;
                if tileset.tile_count != 0 && local >= tileset.tile_count {
                    return Err(ImportError::new(
                        &context,
                        format!("tile gid {gid} is outside tileset {:?}", tileset.name),
                    ));
                }
                let id = u16::try_from(local + 1)
                    .map_err(|_| ImportError::new(&context, "tile id does not fit in u16"))?;
                let coord = TileCoord {
                    x: add(x, raw_layer.x.unwrap_or(0), &context)?,
                    y: add(y, raw_layer.y.unwrap_or(0), &context)?,
                };
                map.set(coord, Tile { id, ..Tile::EMPTY });
                transforms.insert(coord, transform);
                Ok(())
            };
            if infinite {
                for chunk in raw_layer.chunks {
                    let width = required(chunk.width, &context, "chunk width")?;
                    let height = required(chunk.height, &context, "chunk height")?;
                    let x = required(chunk.x, &context, "chunk x")?;
                    let y = required(chunk.y, &context, "chunk y")?;
                    let expected = u64::from(width) * u64::from(height);
                    if chunk.data.len() as u64 != expected {
                        return Err(ImportError::new(
                            &context,
                            format!(
                                "chunk at ({x}, {y}) has {} tiles, expected {expected}",
                                chunk.data.len()
                            ),
                        ));
                    }
                    for (index, gid) in chunk.data.into_iter().enumerate() {
                        let col = (index as u64 % u64::from(width)) as i64;
                        let row = (index as u64 / u64::from(width)) as i64;
                        write(x + col, y + row, gid)?;
                    }
                }
            } else {
                let width = required(raw_layer.width, &context, "width")?;
                let height = required(raw_layer.height, &context, "height")?;
                let expected = u64::from(width) * u64::from(height);
                if raw_layer.data.len() as u64 != expected {
                    return Err(ImportError::new(
                        &context,
                        format!("has {} tiles, expected {expected}", raw_layer.data.len()),
                    ));
                }
                for (index, gid) in raw_layer.data.into_iter().enumerate() {
                    let col = (index as u64 % u64::from(width)) as i64;
                    let row = (index as u64 / u64::from(width)) as i64;
                    write(col, row, gid)?;
                }
            }
            layers.push(TiledLayer {
                name,
                x: i32::try_from(raw_layer.x.unwrap_or(0))
                    .map_err(|_| ImportError::new(&context, "x is out of range"))?,
                y: i32::try_from(raw_layer.y.unwrap_or(0))
                    .map_err(|_| ImportError::new(&context, "y is out of range"))?,
                width: raw_layer.width.unwrap_or(0),
                height: raw_layer.height.unwrap_or(0),
                infinite,
                properties: parse_properties(raw_layer.properties, &context)?,
                tiles: map,
                transforms,
            });
        }

        Ok(Self {
            width: raw.width.unwrap_or(0),
            height: raw.height.unwrap_or(0),
            tile_width,
            tile_height,
            properties,
            layers,
            tilesets,
        })
    }
}
