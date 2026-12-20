//! Template validation (contract rules 4, 5a and 7) and template sets.

use std::collections::BTreeSet;
use std::path::Path;

use super::template::MAX_WEIGHT;
use super::{
    Door, MAX_DOOR_WIDTH, MAX_TEMPLATE_SIDE, MIN_TEMPLATE_SIDE, RoomError, RoomTemplate, Side,
    TemplateLayer,
};
use crate::import::TiledMap;

const MAX_DOORS: usize = 32;
const MAX_OBJECTS: usize = 1024;
const MAX_LAYERS: usize = 64;
const MAX_GROUPS: usize = 16;
const MAX_TEMPLATES: usize = 1024;
const MAX_ONE_WAY: usize = 256;

impl RoomTemplate {
    /// Checks rules 2 to 7 on a template built in code.
    pub fn validate(&self) -> Result<(), RoomError> {
        self.check()
            .map_err(|message| RoomError::template(&self.id, message))
    }

    pub(super) fn checked(self) -> Result<Self, String> {
        self.check().map(|()| self)
    }

    /// The cells of a door, template-relative, along its edge.
    pub fn door_cells(&self, door: &Door) -> impl Iterator<Item = [u32; 2]> + '_ {
        let [w, h] = self.size;
        let side = door.side;
        (door.offset..door.offset + door.width).map(move |along| match side {
            Side::Left => [0, along],
            Side::Right => [w - 1, along],
            Side::Top => [along, 0],
            Side::Bottom => [along, h - 1],
        })
    }

    fn check(&self) -> Result<(), String> {
        let [w, h] = self.size;
        let side_ok = |s: u32| (MIN_TEMPLATE_SIDE..=MAX_TEMPLATE_SIDE).contains(&s);
        if !side_ok(w) || !side_ok(h) {
            return Err(format!("size {w} by {h} is outside 4 to 256 tiles a side"));
        }
        let tag_ok = |t: &String| {
            !t.is_empty()
                && t.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        };
        if self.tags.is_empty() || !self.tags.iter().all(tag_ok) {
            return Err(format!("bad tags {:?}: use a-z, 0-9, _ and -", self.tags));
        }
        let weight_ok = |v: u32| (1..=MAX_WEIGHT as u32).contains(&v);
        if !weight_ok(self.weight) || self.seal_tile == 0 {
            return Err("weight must be 1 to 1000 and seal_tile 1 to 65535".into());
        }
        if self.one_way.len() > MAX_ONE_WAY || self.one_way.contains(&0) {
            return Err("one_way_tiles lists at most 256 tile ids, none 0".into());
        }
        if self.one_way.contains(&self.seal_tile) {
            return Err("seal_tile cannot be a one-way tile".into());
        }
        if self.layers.len() > MAX_LAYERS
            || self.doors.len() > MAX_DOORS
            || self.objects.len() > MAX_OBJECTS
        {
            return Err("at most 64 layers, 32 doors and 1024 objects".into());
        }
        let groups: BTreeSet<_> = self.variant_weights.keys().map(|(g, _)| g).collect();
        if groups.len() > MAX_GROUPS || !self.variant_weights.values().all(|&v| weight_ok(v)) {
            return Err("at most 16 variant groups, with weights 1 to 1000".into());
        }
        let listed = |v: &Option<(String, String)>| {
            v.as_ref()
                .is_none_or(|k| self.variant_weights.contains_key(k))
        };
        for layer in &self.layers {
            if layer.tiles.len() as u64 != u64::from(w) * u64::from(h) || !listed(&layer.variant) {
                return Err(format!(
                    "layer {:?} has the wrong size or variant",
                    layer.name
                ));
            }
        }
        if let Some(o) = self.objects.iter().find(|o| !listed(&o.variant)) {
            return Err(format!("object {:?} names an unknown variant", o.name));
        }
        let mut doors = BTreeSet::new();
        for (i, door) in self.doors.iter().enumerate() {
            let edge = match door.side {
                Side::Left | Side::Right => h,
                Side::Top | Side::Bottom => w,
            };
            if door.width == 0 || door.width > MAX_DOOR_WIDTH || door.offset + door.width > edge {
                return Err(format!(
                    "door {i} does not fit its {} edge",
                    door.side.name()
                ));
            }
            for cell in self.door_cells(door) {
                if !doors.insert(cell) {
                    return Err(format!("door {i} overlaps another door"));
                }
            }
        }
        self.check_edges(&doors)
    }

    /// Rule 5a: edges are closed (by tiles that are not one-way) except at doors, and no
    /// collision layer covers a door.
    fn check_edges(&self, doors: &BTreeSet<[u32; 2]>) -> Result<(), String> {
        let [w, h] = self.size;
        let at = |[x, y]: [u32; 2]| (y * w + x) as usize;
        let collision = || self.layers.iter().filter(|l| l.collision);
        for &cell in doors {
            if let Some(layer) = collision().find(|l| l.tiles[at(cell)] != 0) {
                return Err(format!("layer {:?} covers door cell {cell:?}", layer.name));
            }
        }
        let edge = (0..w)
            .flat_map(|x| [[x, 0], [x, h - 1]])
            .chain((1..h - 1).flat_map(|y| [[0, y], [w - 1, y]]));
        for cell in edge.filter(|c| !doors.contains(c)) {
            let id = |l: &&TemplateLayer| l.tiles[at(cell)];
            let solid = collision()
                .any(|l| l.variant.is_none() && id(&l) != 0 && !self.one_way.contains(&id(&l)));
            if !solid {
                return Err(format!("edge cell {cell:?} is open outside a door"));
            }
        }
        Ok(())
    }
}

/// Templates ordered by id, with unique ids and one tileset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateSet {
    templates: Vec<RoomTemplate>,
}

impl TemplateSet {
    pub fn new(mut templates: Vec<RoomTemplate>) -> Result<Self, RoomError> {
        if templates.len() > MAX_TEMPLATES {
            return Err(RoomError::template(
                "",
                "a set holds at most 1024 templates",
            ));
        }
        templates.iter().try_for_each(RoomTemplate::validate)?;
        templates.sort_by(|a, b| a.id.cmp(&b.id));
        if let Some(pair) = templates.windows(2).find(|p| p[0].id == p[1].id) {
            return Err(RoomError::template(
                &pair[0].id,
                "two templates share this id",
            ));
        }
        let mut named = templates
            .iter()
            .filter_map(|t| t.tileset.as_ref().map(|s| (t, s)));
        if let Some((_, first)) = named.next()
            && let Some((other, _)) = named.find(|(_, s)| *s != first)
        {
            let message = format!("uses a tileset other than {first:?}");
            return Err(RoomError::template(&other.id, message));
        }
        Ok(Self { templates })
    }

    /// Templates from `(id, Tiled JSON)` pairs, such as files embedded with `include_str!`.
    /// Tilesets must be embedded in the maps.
    pub fn from_tiled_json(files: &[(&str, &str)]) -> Result<Self, RoomError> {
        let read = |&(id, json): &(&str, &str)| {
            let map =
                TiledMap::from_json(json).map_err(|e| RoomError::template(id, e.to_string()))?;
            RoomTemplate::from_tiled(id, &map)
        };
        Self::new(files.iter().map(read).collect::<Result<_, _>>()?)
    }

    /// Every `*.tmj` and `*.tmj.json` file in `dir`, in file-name order, named by its stem.
    pub fn load_dir(dir: &Path) -> Result<Self, RoomError> {
        let fail = |e: std::io::Error| RoomError::template("", format!("{}: {e}", dir.display()));
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map_err(fail)?
            .map(|entry| entry.map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect::<Result<_, _>>()
            .map_err(fail)?;
        names.sort();
        let mut templates = Vec::new();
        for name in names {
            let stem = name.strip_suffix(".tmj.json");
            let Some(id) = stem.or_else(|| name.strip_suffix(".tmj")) else {
                continue;
            };
            let map = TiledMap::from_file(dir.join(&name))
                .map_err(|e| RoomError::template(id, e.to_string()))?;
            templates.push(RoomTemplate::from_tiled(id, &map)?);
        }
        Self::new(templates)
    }

    pub fn templates(&self) -> &[RoomTemplate] {
        &self.templates
    }
}
