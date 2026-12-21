//! Tiled `.tmj` JSON import for orthogonal, isometric, staggered isometric and hexagonal maps.

use std::collections::BTreeMap;
use std::path::Path;

use fixed::Fx;
use serde::Deserialize;

use super::{
    ImportError, MapObject, MapPoint, ObjectShape, PropertyMap, TileTransform, parse_value,
};
use crate::{
    Chunk, ChunkCoord, HexGrid, HexOffset, HexOrientation, IsoGrid, StaggerAxis, StaggerIndex,
    StaggeredIsoGrid, Tile, TileCoord, TileMap,
};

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

/// A Tiled object layer's name and custom properties.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TiledObjectLayer {
    pub name: String,
    pub properties: PropertyMap,
}

/// The coordinate unit written to imported objects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TiledUnits {
    /// Fractional tile coordinates, with one tile equal to one engine world unit.
    #[default]
    Tiles,
    /// Tiled's pixel coordinates as fixed-point world units.
    World,
}

/// How a Tiled map lays out its tiles. Tile layers always store column `x` and row `y`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TiledOrientation {
    Orthogonal,
    /// Diamonds: column `x` runs down to the right and row `y` down to the left, as
    /// [`IsoGrid`] draws them.
    Isometric,
    /// Staggered diamonds stored by offset column and row, as [`StaggeredIsoGrid`] draws them.
    Staggered {
        axis: StaggerAxis,
        index: StaggerIndex,
    },
    /// Hexagons stored by offset column and row, as a [`HexGrid`] with this layout stores them.
    /// `side_length` is Tiled's `hexsidelength` in pixels.
    Hexagonal {
        orientation: HexOrientation,
        offset: HexOffset,
        side_length: u32,
    },
}

/// The parsed parts of a Tiled map.
#[derive(Clone, Debug)]
pub struct TiledMap {
    pub orientation: TiledOrientation,
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    pub properties: PropertyMap,
    pub layers: Vec<TiledLayer>,
    pub object_layers: Vec<TiledObjectLayer>,
    pub objects: Vec<MapObject>,
    pub tilesets: Vec<TiledTileset>,
}

#[derive(Deserialize)]
struct RawMap {
    width: Option<u32>,
    height: Option<u32>,
    tilewidth: Option<u32>,
    tileheight: Option<u32>,
    orientation: Option<String>,
    staggeraxis: Option<String>,
    staggerindex: Option<String>,
    hexsidelength: Option<u32>,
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
    objects: Vec<RawObject>,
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
    source: Option<String>,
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

#[derive(Deserialize)]
struct RawPoint {
    x: Option<serde_json::Value>,
    y: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct RawObject {
    id: Option<u32>,
    name: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    class: Option<String>,
    x: Option<serde_json::Value>,
    y: Option<serde_json::Value>,
    width: Option<serde_json::Value>,
    height: Option<serde_json::Value>,
    rotation: Option<serde_json::Value>,
    point: Option<bool>,
    ellipse: Option<bool>,
    polygon: Option<Vec<RawPoint>>,
    polyline: Option<Vec<RawPoint>>,
    #[serde(default)]
    properties: Vec<RawProperty>,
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

fn fx_field(
    value: Option<&serde_json::Value>,
    context: &str,
    field: &str,
) -> Result<Fx, ImportError> {
    match value {
        None => Ok(Fx::ZERO),
        Some(value) if value.is_number() => Fx::parse(&value.to_string())
            .map_err(|error| ImportError::new(context, format!("{field}: {error}"))),
        Some(_) => Err(ImportError::new(
            context,
            format!("{field} must be a number"),
        )),
    }
}

fn in_units(value: Fx, divisor: u32, units: TiledUnits) -> Fx {
    match units {
        TiledUnits::Tiles => value.div(Fx::from_int(divisor as i32)),
        TiledUnits::World => value,
    }
}

fn parse_points(
    raw: Vec<RawPoint>,
    context: &str,
    width: u32,
    height: u32,
    units: TiledUnits,
) -> Result<Vec<MapPoint>, ImportError> {
    raw.into_iter()
        .map(|point| {
            Ok(MapPoint {
                x: in_units(
                    fx_field(point.x.as_ref(), context, "point x")?,
                    width,
                    units,
                ),
                y: in_units(
                    fx_field(point.y.as_ref(), context, "point y")?,
                    height,
                    units,
                ),
            })
        })
        .collect()
}

fn parse_object(
    raw: RawObject,
    layer: &str,
    width: u32,
    height: u32,
    units: TiledUnits,
) -> Result<MapObject, ImportError> {
    let name = raw.name.unwrap_or_default();
    let context = format!("object {name:?} in layer {layer:?}");
    let shape_count = usize::from(raw.polygon.is_some())
        + usize::from(raw.polyline.is_some())
        + usize::from(raw.point == Some(true))
        + usize::from(raw.ellipse == Some(true));
    if shape_count > 1 {
        return Err(ImportError::new(&context, "has more than one shape"));
    }
    let shape = if let Some(polygon) = raw.polygon {
        ObjectShape::Polygon(parse_points(polygon, &context, width, height, units)?)
    } else if let Some(polyline) = raw.polyline {
        ObjectShape::Polyline(parse_points(polyline, &context, width, height, units)?)
    } else if raw.point == Some(true) {
        ObjectShape::Point
    } else if raw.ellipse == Some(true) {
        ObjectShape::Ellipse
    } else {
        ObjectShape::Rectangle
    };
    Ok(MapObject {
        id: raw.id.unwrap_or(0),
        name,
        class: raw.class.or(raw.kind).unwrap_or_default(),
        layer: layer.to_owned(),
        shape,
        x: in_units(fx_field(raw.x.as_ref(), &context, "x")?, width, units),
        y: in_units(fx_field(raw.y.as_ref(), &context, "y")?, height, units),
        width: in_units(
            fx_field(raw.width.as_ref(), &context, "width")?,
            width,
            units,
        ),
        height: in_units(
            fx_field(raw.height.as_ref(), &context, "height")?,
            height,
            units,
        ),
        rotation: fx_field(raw.rotation.as_ref(), &context, "rotation")?,
        properties: parse_properties(raw.properties, &context)?,
    })
}

impl TiledMap {
    /// Parses a `.tmj` string with objects in tile units. An external tileset cannot be loaded
    /// without a base directory; use [`Self::from_file`] for maps with external tilesets.
    pub fn from_json(json: &str) -> Result<Self, ImportError> {
        Self::parse(json, None, TiledUnits::Tiles)
    }

    /// Parses a `.tmj` string with objects in the chosen units.
    pub fn from_json_with(json: &str, units: TiledUnits) -> Result<Self, ImportError> {
        Self::parse(json, None, units)
    }

    /// Reads a `.tmj` file and resolves external tileset sources relative to it.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, ImportError> {
        Self::from_file_with(path, TiledUnits::Tiles)
    }

    /// Reads a `.tmj` file with objects in the chosen units.
    pub fn from_file_with(path: impl AsRef<Path>, units: TiledUnits) -> Result<Self, ImportError> {
        let path = path.as_ref();
        let context = format!("map {}", path.display());
        let json = std::fs::read_to_string(path)
            .map_err(|error| ImportError::new(&context, format!("cannot read file: {error}")))?;
        Self::parse(&json, path.parent(), units)
    }

    fn parse(json: &str, base: Option<&Path>, units: TiledUnits) -> Result<Self, ImportError> {
        let raw: RawMap = serde_json::from_str(json)
            .map_err(|error| ImportError::new("map", format!("malformed JSON: {error}")))?;
        let orientation = parse_orientation(&raw)?;
        let tile_width = required(raw.tilewidth, "map", "tilewidth")?;
        let tile_height = required(raw.tileheight, "map", "tileheight")?;
        if tile_width == 0 || tile_height == 0 {
            return Err(ImportError::new("map", "tile dimensions must be positive"));
        }
        let properties = parse_properties(raw.properties, "map")?;
        let mut tilesets = Vec::with_capacity(raw.tilesets.len());
        for reference in raw.tilesets {
            let first_gid = required(reference.firstgid, "tileset", "firstgid")?;
            let external = reference.source.as_deref().map(|source| {
                let base = base.ok_or_else(|| {
                    ImportError::new(
                        format!("tileset {source:?}"),
                        "external tileset needs a file base; use from_file",
                    )
                })?;
                let path = base.join(source);
                let text = std::fs::read_to_string(&path).map_err(|error| {
                    ImportError::new(
                        format!("tileset {source:?}"),
                        format!("cannot read {}: {error}", path.display()),
                    )
                })?;
                serde_json::from_str::<RawTileset>(&text).map_err(|error| {
                    ImportError::new(
                        format!("tileset {source:?}"),
                        format!("malformed JSON: {error}"),
                    )
                })
            });
            let raw_tileset = match external {
                Some(Ok(tileset)) => tileset,
                Some(Err(error)) => return Err(error),
                None => reference,
            };
            let name = raw_tileset.name.unwrap_or_default();
            tilesets.push(TiledTileset {
                first_gid,
                name,
                tile_width: required(raw_tileset.tilewidth, "tileset", "tilewidth")?,
                tile_height: required(raw_tileset.tileheight, "tileset", "tileheight")?,
                tile_count: raw_tileset.tilecount.unwrap_or(0),
                columns: raw_tileset.columns.unwrap_or(0),
                properties: parse_properties(raw_tileset.properties, "tileset")?,
            });
        }
        tilesets.sort_by_key(|tileset| tileset.first_gid);

        let mut layers = Vec::new();
        let mut object_layers = Vec::new();
        let mut objects = Vec::new();
        for raw_layer in raw.layers {
            let name = raw_layer.name.clone().unwrap_or_default();
            if raw_layer.kind == "objectgroup" {
                object_layers.push(TiledObjectLayer {
                    name: name.clone(),
                    properties: parse_properties(raw_layer.properties, &format!("layer {name:?}"))?,
                });
                // Isometric maps place objects on the unprojected grid, where a tile is
                // `tileheight` pixels along both axes.
                let object_width = match orientation {
                    TiledOrientation::Isometric => tile_height,
                    _ => tile_width,
                };
                for object in raw_layer.objects {
                    objects.push(parse_object(
                        object,
                        &name,
                        object_width,
                        tile_height,
                        units,
                    )?);
                }
                continue;
            }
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
            orientation,
            width: raw.width.unwrap_or(0),
            height: raw.height.unwrap_or(0),
            tile_width,
            tile_height,
            properties,
            layers,
            object_layers,
            objects,
            tilesets,
        })
    }
}

impl TiledMap {
    /// The [`IsoGrid`] of an isometric map, in Tiled pixels, or `None` for other orientations
    /// or tiles too large for `Fx`.
    pub fn iso_grid(&self) -> Option<IsoGrid> {
        if self.orientation != TiledOrientation::Isometric {
            return None;
        }
        Some(IsoGrid::new(
            pixels(self.tile_width)?,
            pixels(self.tile_height)?,
        ))
    }

    /// The [`StaggeredIsoGrid`] of a staggered isometric map, in Tiled pixels, or `None` for
    /// other orientations or tiles too large for `Fx`.
    pub fn staggered_iso_grid(&self) -> Option<StaggeredIsoGrid> {
        let TiledOrientation::Staggered { axis, index } = self.orientation else {
            return None;
        };
        Some(StaggeredIsoGrid::new(
            axis,
            index,
            pixels(self.tile_width)?,
            pixels(self.tile_height)?,
        ))
    }

    /// The [`HexGrid`] of a hexagonal map, in Tiled pixels with its side length, or `None` for
    /// other orientations or tiles too large for `Fx`.
    pub fn hex_grid(&self) -> Option<HexGrid> {
        let TiledOrientation::Hexagonal {
            orientation,
            offset,
            side_length,
        } = self.orientation
        else {
            return None;
        };
        let grid = HexGrid::new(
            orientation,
            offset,
            pixels(self.tile_width)?,
            pixels(self.tile_height)?,
        );
        Some(grid.with_side(pixels(side_length)?))
    }
}

/// `n` pixels as `Fx`, when it fits.
fn pixels(n: u32) -> Option<Fx> {
    i32::try_from(n)
        .ok()
        .filter(|&n| n <= i32::from(i16::MAX))
        .map(Fx::from_int)
}

fn parse_orientation(raw: &RawMap) -> Result<TiledOrientation, ImportError> {
    let orientation = raw.orientation.as_deref().unwrap_or("orthogonal");
    match orientation {
        "orthogonal" => Ok(TiledOrientation::Orthogonal),
        "isometric" => Ok(TiledOrientation::Isometric),
        "staggered" => {
            let axis = match raw.staggeraxis.as_deref() {
                Some("y") => StaggerAxis::Y,
                Some("x") => StaggerAxis::X,
                other => {
                    let msg = format!(
                        "staggered orientation needs staggeraxis \"x\" or \"y\", got {other:?}"
                    );
                    return Err(ImportError::new("map", msg));
                }
            };
            let index = match raw.staggerindex.as_deref() {
                Some("odd") => StaggerIndex::Odd,
                Some("even") => StaggerIndex::Even,
                other => {
                    let msg = format!(
                        "staggered orientation needs staggerindex \"odd\" or \"even\", got {other:?}"
                    );
                    return Err(ImportError::new("map", msg));
                }
            };
            Ok(TiledOrientation::Staggered { axis, index })
        }
        "hexagonal" => {
            let orientation = match raw.staggeraxis.as_deref() {
                Some("y") => HexOrientation::PointyTop,
                Some("x") => HexOrientation::FlatTop,
                other => {
                    return Err(ImportError::new(
                        "map",
                        format!(
                            "hexagonal orientation needs staggeraxis \"x\" or \"y\", got {other:?}"
                        ),
                    ));
                }
            };
            let offset = match raw.staggerindex.as_deref() {
                Some("odd") => HexOffset::Odd,
                Some("even") => HexOffset::Even,
                other => {
                    return Err(ImportError::new(
                        "map",
                        format!(
                            "hexagonal orientation needs staggerindex \"odd\" or \"even\", got {other:?}"
                        ),
                    ));
                }
            };
            let long = match orientation {
                HexOrientation::PointyTop => raw.tileheight,
                HexOrientation::FlatTop => raw.tilewidth,
            };
            let side_length = raw.hexsidelength.or(long.map(|n| n / 2)).unwrap_or(0);
            Ok(TiledOrientation::Hexagonal {
                orientation,
                offset,
                side_length,
            })
        }
        other => Err(ImportError::new(
            "map",
            format!("unsupported orientation {other:?}"),
        )),
    }
}
