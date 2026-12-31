//! The cloth in the extras of a glTF file's joints, as the cloth contract has it (CLO-29).

use crate::animation::{SkinBindAsset3d, extract_skins};
use crate::cloth_rules::{ClothFeelRule3d, ClothRowRule3d, ClothRules3d, ClothSheetRule3d};
use crate::cloth_sheets::check_sheets;
use crate::forward::{AuthoredForward, resolve_forward};
use crate::joint_extras::{Three, angle, bits, number, read, turned};
use crate::schema::{GlbCollider, JsonDecimal};
use crate::{Asset3dError, parse_and_validate_glb};
use fixed::{Angle, Fx, Vec3Fx};
use serde::Deserialize;
use serde_json::value::RawValue;
use std::collections::BTreeMap;

/// The cap of `skel3d::ClothRig3d::new`.
const MOST_JOINTS: usize = 16;

type Two = [JsonDecimal; 2];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClothExtras {
    sheet: String,
    row: u32,
    out: Option<Three>,
    tail: Option<Three>,
    settings: Option<Box<RawValue>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsExtras {
    closed: Option<bool>,
    radius: JsonDecimal,
    back: Two,
    hertz: Option<Two>,
    damping: Option<JsonDecimal>,
    gravity: Option<JsonDecimal>,
    drag: Option<JsonDecimal>,
    wind: Option<JsonDecimal>,
    groups: Option<Vec<u32>>,
    bend: Option<JsonDecimal>,
    swing: Option<JsonDecimal>,
    fold: Option<JsonDecimal>,
    give: Option<JsonDecimal>,
    shear: Option<JsonDecimal>,
}

impl SettingsExtras {
    fn feel(&self) -> Result<ClothFeelRule3d, String> {
        let or = |name: &str, v: &Option<JsonDecimal>, n: i32, d: i32| match v {
            Some(v) => number(name, v),
            None => Ok(Fx::ratio(n, d)),
        };
        let turn = |name: &str, v: &Option<JsonDecimal>, other: i32| match v {
            Some(v) => angle(name, v, 0),
            None => Ok(Angle::from_degrees(other)),
        };
        let two = |name: &str, [a, b]: &Two| Ok::<_, String>([number(name, a)?, number(name, b)?]);
        let hertz = self.hertz.as_ref().map(|v| two("hertz", v));
        // What is left out has the value of `skel3d::ClothFeel3d::cloak`, but for the two lengths, which no size shares.
        let feel = ClothFeelRule3d {
            hertz: hertz.unwrap_or(Ok([Fx::ratio(9, 10), Fx::ratio(2, 5)]))?,
            damping: or("damping", &self.damping, 5, 2)?,
            gravity: or("gravity", &self.gravity, 49, 5)?,
            drag: or("drag", &self.drag, 4, 5)?,
            wind: or("wind", &self.wind, 1, 1)?,
            radius: number("radius", &self.radius)?,
            groups: bits(self.groups.as_deref().unwrap_or_default())?,
            back: two("back", &self.back)?,
            bend: turn("bend", &self.bend, 25)?,
            swing: turn("swing", &self.swing, 90)?,
            fold: or("fold", &self.fold, 1, 2)?,
            give: or("give", &self.give, 21, 20)?,
            shear: or("shear", &self.shear, 11, 10)?,
        };
        feel.check()?;
        Ok(feel)
    }
}

/// A joint that is in a cloth, and what its node says about that.
struct Given {
    joint: u16,
    name: String,
    cloth: ClothExtras,
}

impl Given {
    fn wrong(&self, problem: impl std::fmt::Display) -> Asset3dError {
        wrong(&self.name, problem)
    }
}

fn wrong(name: &str, problem: impl std::fmt::Display) -> Asset3dError {
    Asset3dError::BadJointRule {
        joint: name.to_owned(),
        problem: format!("cloth: {problem}"),
    }
}

/// The joints of a row from the top down.
fn chain(mut left: Vec<Given>, skin: &SkinBindAsset3d) -> Result<Vec<Given>, Asset3dError> {
    if let Some(more) = left.get(MOST_JOINTS) {
        return Err(more.wrong("a row has more than 16 joints"));
    }
    let parent = |g: &Given| skin.joints[usize::from(g.joint)].parent;
    let hangs = |g: &Given| left.iter().any(|over| parent(g) == Some(over.joint));
    let top = left.iter().position(|g| !hangs(g)).unwrap_or(0);
    let mut last = left.remove(top);
    let mut row = Vec::with_capacity(left.len() + 1);
    while let Some(next) = left.iter().position(|g| parent(g) == Some(last.joint)) {
        row.push(std::mem::replace(&mut last, left.remove(next)));
    }
    row.push(last);
    let Some(other) = left.first() else {
        return Ok(row);
    };
    let ClothExtras { sheet, row, .. } = &other.cloth;
    let problem = format!("the joints of row {row} of sheet {sheet:?} are not one chain");
    Err(other.wrong(problem))
}

/// The rule of a row whose joints are given from the top down.
fn row_rule(row: &[Given], forward: AuthoredForward) -> Result<ClothRowRule3d, Asset3dError> {
    let (first, last) = (&row[0], &row[row.len() - 1]);
    if let Some(g) = row[1..].iter().find(|g| g.cloth.out.is_some()) {
        return Err(g.wrong("only the first joint of a row has out"));
    }
    let mut above = row[..row.len() - 1].iter();
    if let Some(g) = above.find(|g| g.cloth.tail.is_some()) {
        return Err(g.wrong("only the last joint of a row has a tail"));
    }
    let place = |g: &Given, name: &str, v: &Three| {
        turned(name, v, forward).map_err(|problem| g.wrong(problem))
    };
    let Some(out) = &first.cloth.out else {
        return Err(first.wrong("the first joint of a row needs out"));
    };
    let out = place(first, "out", out)?;
    if out == Vec3Fx::ZERO {
        return Err(first.wrong("out has no length"));
    }
    let tail = last.cloth.tail.as_ref().map(|v| place(last, "tail", v));
    Ok(ClothRowRule3d {
        first: first.joint,
        last: last.joint,
        tail: tail.transpose()?.unwrap_or(Vec3Fx::ZERO),
        out,
    })
}

/// The settings of a sheet, which the first joint of its first row has and no other.
fn settings(rows: &[Vec<Given>]) -> Result<(bool, ClothFeelRule3d), Asset3dError> {
    let first = &rows[0][0];
    let mut others = rows.iter().flatten().skip(1);
    if let Some(g) = others.find(|g| g.cloth.settings.is_some()) {
        return Err(g.wrong("only the first joint of row 0 has settings"));
    }
    let Some(raw) = &first.cloth.settings else {
        return Err(first.wrong("the first joint of row 0 needs settings"));
    };
    read::<SettingsExtras>(raw)
        .and_then(|s| Ok((s.closed.unwrap_or(false), s.feel()?)))
        .map_err(|problem| first.wrong(format!("settings: {problem}")))
}

impl ClothRules3d {
    /// The cloth that the joints of a `.glb`'s first skin have in their extras.
    pub fn from_glb(bytes: &[u8]) -> Result<Self, Asset3dError> {
        let glb = parse_and_validate_glb(bytes)?;
        let joints = glb.root.skins.first().map_or(&[][..], |s| &s.joints);
        let joints: BTreeMap<u32, usize> = joints.iter().copied().zip(0..).collect();
        let mut sheets: BTreeMap<String, BTreeMap<u32, Vec<Given>>> = BTreeMap::new();
        for (i, node) in (0u32..).zip(&glb.root.nodes) {
            let extras = node.extras.as_ref().and_then(|e| e.linterna.as_ref());
            let Some((extras, raw)) = extras.and_then(|e| Some((e, e.cloth.as_ref()?))) else {
                continue;
            };
            let name = node.name.clone().unwrap_or_else(|| format!("node {i}"));
            let joint = joints.get(&i).and_then(|&j| u16::try_from(j).ok());
            let Some(joint) = joint else {
                return Err(wrong(&name, "is not a joint of the file's first skin"));
            };
            if extras.spring.is_some() {
                return Err(wrong(
                    &name,
                    "cloth and spring do not go together on one joint",
                ));
            }
            if let Some(GlbCollider::Springs(_)) = extras.collider {
                return Err(wrong(
                    &name,
                    "cloth and collider do not go together on one joint",
                ));
            }
            let cloth: ClothExtras = read(raw).map_err(|problem| wrong(&name, problem))?;
            let rows = sheets.entry(cloth.sheet.clone()).or_default();
            let row = rows.entry(cloth.row).or_default();
            row.push(Given { joint, name, cloth });
        }
        let mut rules = Self::default();
        if sheets.is_empty() {
            return Ok(rules);
        }
        let forward = resolve_forward(&glb.root)?;
        let skins = extract_skins(&glb, forward)?;
        let skin = &skins[0];
        // By the bytes of their names, which is how text is ordered.
        for (name, rows) in sheets {
            if let Some((want, (row, given))) = (0..).zip(&rows).find(|(n, (row, _))| n != *row) {
                let problem = format!("sheet {name:?} has a row {row} and no row {want}");
                return Err(given[0].wrong(problem));
            }
            let rows = rows.into_values().map(|row| chain(row, skin));
            let rows = rows.collect::<Result<Vec<_>, _>>()?;
            let (closed, feel) = settings(&rows)?;
            let rows = rows.iter().map(|row| row_rule(row, forward));
            rules.sheets.push(ClothSheetRule3d {
                rows: rows.collect::<Result<_, _>>()?,
                closed,
                feel,
            });
        }
        check_sheets(skin, &rules.sheets).map_err(|(joint, problem)| {
            let node = joints.iter().find(|&(_, &j)| j == usize::from(joint));
            let node = node.map_or(0, |(&node, _)| node);
            let name = glb.root.nodes[node as usize].name.clone();
            wrong(&name.unwrap_or_else(|| format!("node {node}")), problem)
        })?;
        rules.joints = skin.joints.len() as u32;
        Ok(rules)
    }
}
