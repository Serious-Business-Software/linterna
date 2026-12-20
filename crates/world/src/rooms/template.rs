//! Room templates read from Tiled maps (contract rules 1 to 7).

use std::collections::{BTreeMap, BTreeSet};

use fixed::Fx;

use super::RoomError;
use crate::TileCoord;
use crate::import::{
    MapObject, PropertyMap, PropertyValue, TileTransform, TiledMap, TiledOrientation,
};

pub const MIN_TEMPLATE_SIDE: u32 = 4;
pub const MAX_TEMPLATE_SIDE: u32 = 256;
pub const MAX_DOOR_WIDTH: u32 = 64;
pub(super) const MAX_WEIGHT: i64 = 1000;

/// The edge of a room a door lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }

    pub fn name(self) -> &'static str {
        ["left", "right", "top", "bottom"][self as usize]
    }

    fn parse(name: &str) -> Option<Self> {
        [Self::Left, Self::Right, Self::Top, Self::Bottom]
            .into_iter()
            .find(|side| side.name() == name)
    }
}

/// A 1-tile-thick opening on one edge: `offset` is its first tile along the edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Door {
    pub side: Side,
    pub offset: u32,
    pub width: u32,
    pub kind: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObjectKind {
    Spawn,
    Loot,
    Marker,
}

/// A spawn, loot point or marker, in tiles relative to the template's top-left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateObject {
    pub kind: ObjectKind,
    pub class: String,
    pub name: String,
    pub x: Fx,
    pub y: Fx,
    pub width: Fx,
    pub height: Fx,
    pub table: Option<String>,
    /// `(group, option)` when the object's layer is a variant.
    pub variant: Option<(String, String)>,
    pub properties: PropertyMap,
}

/// One tile layer: `tiles` holds `w * h` ids row by row, 0 for empty. `name` is the art layer it
/// writes into (after `into`); collision layers merge into the level's collision map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateLayer {
    pub name: String,
    pub collision: bool,
    pub variant: Option<(String, String)>,
    pub tiles: Vec<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomTemplate {
    pub id: String,
    pub size: [u32; 2],
    pub tags: BTreeSet<String>,
    pub weight: u32,
    pub seal_tile: u16,
    pub tileset: Option<String>,
    pub layers: Vec<TemplateLayer>,
    /// Collision tile ids that are one-way ledges: passable from below and from the side,
    /// standable from above, droppable through.
    pub one_way: BTreeSet<u16>,
    pub doors: Vec<Door>,
    pub objects: Vec<TemplateObject>,
    /// The weight of each `(group, option)`.
    pub variant_weights: BTreeMap<(String, String), u32>,
}

fn string(props: &PropertyMap, key: &str) -> Option<String> {
    match props.get(key) {
        Some(PropertyValue::String(s)) => Some(s.clone()),
        _ => None,
    }
}

fn int(props: &PropertyMap, key: &str, default: i64, max: i64) -> Result<i64, String> {
    match props.get(key) {
        None => Ok(default),
        Some(PropertyValue::Int(v)) if (1..=max).contains(v) => Ok(*v),
        Some(_) => Err(format!("property {key:?} must be an int from 1 to {max}")),
    }
}

/// The one-way tile ids: the map's `one_way_tiles` property, else the tileset's, as an int or a
/// comma-separated string of ids 1 to 65535.
fn one_way(map: &TiledMap) -> Result<BTreeSet<u16>, String> {
    let key = "one_way_tiles";
    let tileset = map.tilesets.first().and_then(|t| t.properties.get(key));
    let bad = || format!("property {key:?} lists tile ids 1 to 65535, comma-separated");
    let id = |v: i64| u16::try_from(v).ok().filter(|&id| id != 0).ok_or_else(bad);
    match map.properties.get(key).or(tileset) {
        None => Ok(BTreeSet::new()),
        Some(PropertyValue::Int(v)) => Ok(BTreeSet::from([id(*v)?])),
        Some(PropertyValue::String(s)) if s.trim().is_empty() => Ok(BTreeSet::new()),
        Some(PropertyValue::String(s)) => s
            .split(',')
            .map(|p| p.trim().parse::<i64>().map_err(|_| bad()).and_then(id))
            .collect(),
        Some(_) => Err(bad()),
    }
}

fn whole(v: Fx) -> Option<u32> {
    (v.raw() >= 0 && v.raw() % Fx::ONE.raw() == 0).then(|| (v.raw() / Fx::ONE.raw()) as u32)
}

/// A layer's `(group, option)` and the option's weight, from its properties.
fn variant(name: &str, props: &PropertyMap) -> Result<Option<(String, String, u32)>, String> {
    let Some(group) = string(props, "variant") else {
        return Ok(None);
    };
    let option = string(props, "option").unwrap_or_else(|| name.to_owned());
    let weight = int(props, "variant_weight", 1, MAX_WEIGHT)? as u32;
    Ok(Some((group, option, weight)))
}

impl RoomTemplate {
    /// Reads a template from an orthogonal Tiled map parsed in tile units (rules 1 to 7).
    pub fn from_tiled(id: &str, map: &TiledMap) -> Result<Self, RoomError> {
        Self::read(id, map).map_err(|message| RoomError::template(id, message))
    }

    fn read(id: &str, map: &TiledMap) -> Result<Self, String> {
        if map.orientation != TiledOrientation::Orthogonal {
            return Err("only orthogonal maps can be templates".into());
        }
        if map.tilesets.len() > 1 {
            return Err("a template uses at most one tileset".into());
        }
        let (w, h) = (map.width, map.height);
        let tags = string(&map.properties, "tags").ok_or("missing the string property \"tags\"")?;
        let mut weights = BTreeMap::new();
        let mut note = |v: &Option<(String, String, u32)>| {
            v.as_ref().map(|(group, option, weight)| {
                let key = (group.clone(), option.clone());
                weights.entry(key.clone()).or_insert(*weight);
                key
            })
        };
        let mut layers = Vec::new();
        for layer in &map.layers {
            let at = format!("layer {:?}", layer.name);
            if layer.infinite || (layer.x, layer.y, layer.width, layer.height) != (0, 0, w, h) {
                return Err(format!("{at} must be finite, {w} by {h}, at 0, 0"));
            }
            if layer.transforms.values().any(|t| *t != TileTransform::NONE) {
                return Err(format!("{at} flips or rotates a tile"));
            }
            let found =
                variant(&layer.name, &layer.properties).map_err(|e| format!("{at}: {e}"))?;
            let tiles = (0..h as i32)
                .flat_map(|y| (0..w as i32).map(move |x| TileCoord { x, y }))
                .map(|at| layer.tiles.get(at).id)
                .collect();
            layers.push(TemplateLayer {
                name: string(&layer.properties, "into").unwrap_or_else(|| layer.name.clone()),
                collision: layer.name == "solid"
                    || layer.properties.get("solid") == Some(&PropertyValue::Bool(true)),
                variant: note(&found),
                tiles,
            });
        }
        let mut object_layers = BTreeMap::new();
        for layer in &map.object_layers {
            let found = variant(&layer.name, &layer.properties)
                .map_err(|e| format!("layer {:?}: {e}", layer.name))?;
            if object_layers
                .insert(layer.name.clone(), note(&found))
                .is_some()
            {
                return Err(format!("two object layers are named {:?}", layer.name));
            }
        }
        let (mut doors, mut objects) = (Vec::new(), Vec::new());
        for object in &map.objects {
            let in_variant = object_layers.get(&object.layer).cloned().flatten();
            read_object(object, [w, h], in_variant, &mut doors, &mut objects).map_err(|e| {
                format!("object {:?} in layer {:?}: {e}", object.name, object.layer)
            })?;
        }
        Self {
            id: id.to_owned(),
            size: [w, h],
            tags: tags.split(',').map(|t| t.trim().to_owned()).collect(),
            weight: int(&map.properties, "weight", 1, MAX_WEIGHT)? as u32,
            seal_tile: int(&map.properties, "seal_tile", 1, 65535)? as u16,
            tileset: map.tilesets.first().map(|t| t.name.clone()),
            layers,
            one_way: one_way(map)?,
            doors,
            objects,
            variant_weights: weights,
        }
        .checked()
    }
}

fn read_object(
    o: &MapObject,
    [w, h]: [u32; 2],
    variant: Option<(String, String)>,
    doors: &mut Vec<Door>,
    objects: &mut Vec<TemplateObject>,
) -> Result<(), String> {
    if o.rotation != Fx::ZERO {
        return Err("rotated objects are not supported".into());
    }
    let inside = o.x >= Fx::ZERO
        && o.y >= Fx::ZERO
        && o.width >= Fx::ZERO
        && o.height >= Fx::ZERO
        && o.x.add(o.width) <= Fx::from_int(w as i32)
        && o.y.add(o.height) <= Fx::from_int(h as i32);
    if !inside {
        return Err("lies outside the room".into());
    }
    if o.class != "door" {
        let kind = match o.class.as_str() {
            "spawn" => ObjectKind::Spawn,
            "loot" => ObjectKind::Loot,
            _ => ObjectKind::Marker,
        };
        objects.push(TemplateObject {
            kind,
            class: o.class.clone(),
            name: o.name.clone(),
            x: o.x,
            y: o.y,
            width: o.width,
            height: o.height,
            table: string(&o.properties, "table"),
            variant,
            properties: o.properties.clone(),
        });
        return Ok(());
    }
    if variant.is_some() {
        return Err("doors cannot be in a variant layer".into());
    }
    let [Some(x), Some(y), Some(dw), Some(dh)] = [o.x, o.y, o.width, o.height].map(whole) else {
        return Err("a door needs whole-tile x, y, width and height".into());
    };
    let mut sides = Vec::new();
    if dw == 1 && x == 0 {
        sides.push(Side::Left);
    }
    if dw == 1 && x == w - 1 {
        sides.push(Side::Right);
    }
    if dh == 1 && y == 0 {
        sides.push(Side::Top);
    }
    if dh == 1 && y == h - 1 {
        sides.push(Side::Bottom);
    }
    let side = match string(&o.properties, "side") {
        Some(name) => Side::parse(&name)
            .filter(|s| sides.contains(s))
            .ok_or(format!("side {name:?} does not match the door's position"))?,
        None if sides.len() == 1 => sides[0],
        None if sides.is_empty() => return Err("a door must lie 1 tile thick on an edge".into()),
        None => return Err("a door on two edges needs the string property \"side\"".into()),
    };
    let (offset, width) = match side {
        Side::Left | Side::Right => (y, dh),
        Side::Top | Side::Bottom => (x, dw),
    };
    doors.push(Door {
        side,
        offset,
        width,
        kind: string(&o.properties, "kind").unwrap_or_default(),
    });
    Ok(())
}
