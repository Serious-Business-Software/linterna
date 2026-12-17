//! The DragonBones JSON reader (rules 3 and 31), written from the public description of the 5.5 export format in
//! the DragonBones Tools repository and from exports made for this project's tests; no DragonBones runtime code
//! was consulted. DragonBones' world is y-down and its skews turn clockwise on screen, so every local transform is
//! mirrored through the x axis: y is negated, a bone's rotation is `-skY` and its y axis keeps `skY - skX` of shear
//! (so x shear is 0). The bend of an IK constraint flips with it. Lengths are multiplied by the asset scale.

use super::dragonbones_anim::{Clock, Setup};
use super::{Features, ImportError, Imported, Obj, Read, check_depth};
use fixed::{Affine, Fx};
use game::Rgba;
use skel::{BoneData, EventData, Inherit, Local, SkeletonData, SlotData};
use std::collections::BTreeMap;

const ONE: i64 = 65536;
const BONE_KEYS: [&str; 9] = [
    "name",
    "parent",
    "length",
    "transform",
    "inheritTranslation",
    "inheritRotation",
    "inheritScale",
    "inheritReflection",
    "userData",
];
const TOP_LEVEL: [&str; 7] = [
    "name",
    "version",
    "compatibleVersion",
    "frameRate",
    "isGlobal",
    "userData",
    "armature",
];

/// Reads a DragonBones 5.5 export's armature as the skeleton `name` (the armature of that name when the file has
/// several), with lengths multiplied by `scale` (exact decimal text). `size` gives an image's width and height in
/// pixels by its path, since the export does not record them. `ignore` lists unsupported features to drop with a
/// warning instead of refusing them.
pub fn import(
    text: &str,
    name: &str,
    scale: &str,
    ignore: &[String],
    size: &dyn Fn(&str) -> Option<(u32, u32)>,
) -> Result<Imported, ImportError> {
    check_depth(text)?;
    let file = Obj::parse(text, "the DragonBones export")?;
    if let Some((key, _)) = file
        .fields
        .iter()
        .find(|(k, _)| !TOP_LEVEL.contains(&k.as_str()))
    {
        return Err(ImportError::one(format!(
            "{}: unknown key {key:?}",
            file.what
        )));
    }
    // DragonBones writes 0 here; anything else means global transforms.
    if file
        .raw("isGlobal")
        .is_some_and(|v| !matches!(v.get(), "0" | "false"))
    {
        return Err(ImportError::one(
            "the DragonBones export: global transforms (isGlobal), so export with local transforms",
        ));
    }
    let version = file.str("version")?.unwrap_or_default();
    if version != "5.5" {
        return Err(ImportError::one(format!(
            "DragonBones version {version:?}: only 5.5 is read"
        )));
    }
    let arm = armature(&file, name)?;
    let kind = arm.str("type")?.unwrap_or_else(|| "Armature".to_string());
    if kind != "Armature" {
        return Err(ImportError::one(format!(
            "{}: type {kind:?}; only skeletal armatures are read",
            arm.what
        )));
    }
    let mut features = Features::new(ignore);
    let mut r = Reader {
        scale,
        size,
        features: &mut features,
        shown: Vec::new(),
        events: Vec::new(),
        dropped_ik: Vec::new(),
        displays: BTreeMap::new(),
        bones: Vec::new(),
        slots: Vec::new(),
    };
    r.bones(&arm)?;
    r.slots(&arm)?;
    let (skins, names) = r.skins(&arm)?;
    r.attach(&names, &skins[0])?;
    let ik = r.ik(&arm)?;
    let rate = arm.int("frameRate", file.int("frameRate", 24)?)?;
    if rate <= 0 {
        return Err(ImportError::one(format!("{}: frame rate {rate}", arm.what)));
    }
    let animations = r.animations(
        &arm,
        &Setup {
            ik: &ik,
            skins: &skins,
            names: &names,
        },
        Clock(i64::from(rate), i64::MAX),
    )?;
    let data = SkeletonData {
        name: name.to_string(),
        bones: std::mem::take(&mut r.bones),
        slots: std::mem::take(&mut r.slots),
        skins,
        animations,
        ik,
        events: std::mem::take(&mut r.events),
        source: Some(format!("dragonbones {version}")),
        fingerprint: 0,
    };
    let imported = features.finish(data.to_json())?;
    SkeletonData::from_json(&imported.json, &|_| true)
        .map_err(|e| ImportError::one(e.to_string()))?;
    Ok(imported)
}

/// The armature to read: the only one, or the one named `name`.
fn armature<'a>(file: &Obj<'a>, name: &str) -> Read<Obj<'a>> {
    let mut all = Vec::new();
    for raw in file.items("armature")? {
        let a = Obj::parse(raw.get(), "an armature")?;
        let n = a.str("name")?.unwrap_or_default();
        all.push(Obj {
            what: format!("armature {n:?}"),
            ..a
        });
    }
    if all.len() == 1 {
        return Ok(all.remove(0));
    }
    let names: Vec<String> = all.iter().map(|a| a.what.clone()).collect();
    let wanted = format!("armature {name:?}");
    all.into_iter().find(|a| a.what == wanted).ok_or_else(|| {
        ImportError::one(format!(
            "the export has {} armatures and none is named {name:?}: {}",
            names.len(),
            names.join(", ")
        ))
    })
}

pub(super) struct Reader<'s, 'f, 'i> {
    pub(super) scale: &'s str,
    pub(super) size: &'s dyn Fn(&str) -> Option<(u32, u32)>,
    pub(super) features: &'f mut Features<'i>,
    pub(super) bones: Vec<BoneData>,
    pub(super) slots: Vec<SlotData>,
    /// Each slot's setup display index, until `attach` names it.
    pub(super) shown: Vec<i32>,
    /// The events met so far in the animations, in that order.
    pub(super) events: Vec<EventData>,
    /// IK constraints dropped because their feature is ignored; their timelines are dropped too.
    pub(super) dropped_ik: Vec<String>,
    /// Every display by (skin, slot, its own name): its attachment key and its transform, for deform timelines.
    pub(super) displays: BTreeMap<(u16, u16, String), (String, Affine)>,
}

/// `v` as an `i32`, or an error naming `what`.
pub(super) fn fit(v: i64, what: &str) -> Read<i32> {
    i32::try_from(v).map_err(|_| ImportError::one(format!("{what}: out of range")))
}

/// A boolean that some exports write as the text `"true"` or `"false"`.
pub(super) fn boolish(o: &Obj, key: &str, default: bool) -> Read<bool> {
    match o.raw(key).map(|v| v.get()) {
        None => Ok(default),
        Some("true" | "\"true\"") => Ok(true),
        Some("false" | "\"false\"") => Ok(false),
        Some(other) => Err(ImportError::one(format!(
            "{} `{key}`: {other} is not true or false",
            o.what
        ))),
    }
}

impl Reader<'_, '_, '_> {
    pub(super) fn bone(&self, name: &str) -> Read<u16> {
        let i = self.bones.iter().position(|b| b.name == name);
        let i = i.ok_or_else(|| ImportError::one(format!("unknown bone {name:?}")))?;
        Ok(i as u16)
    }

    /// A `transform` object (absent means none) as a y-up local transform.
    pub(super) fn local(&self, t: Option<&Obj>) -> Read<Local> {
        let Some(t) = t else {
            return Ok(Local::IDENTITY);
        };
        let (sk_x, sk_y) = (
            i64::from(t.num("skX", ONE, 0)?),
            i64::from(t.num("skY", ONE, 0)?),
        );
        Ok(Local {
            x: Fx(t.length("x", self.scale, ONE)?),
            y: Fx(fit(-i64::from(t.length("y", self.scale, ONE)?), &t.what)?),
            rotation: Fx(fit(-sk_y, &t.what)?),
            scale_x: Fx(t.num("scX", ONE, ONE as i32)?),
            scale_y: Fx(t.num("scY", ONE, ONE as i32)?),
            shear_x: Fx::ZERO,
            shear_y: Fx(fit(sk_y - sk_x, &t.what)?),
        })
    }

    fn bones(&mut self, arm: &Obj) -> Read<()> {
        for raw in arm.items("bone")? {
            let b = Obj::parse(raw.get(), "a bone")?;
            let name = b.str("name")?.unwrap_or_default();
            let b = Obj {
                what: format!("bone {name:?}"),
                ..b
            };
            self.known(&b, "bone", &BONE_KEYS);
            let parent = b.str("parent")?.map(|p| self.bone(&p)).transpose()?;
            for key in ["inheritTranslation", "inheritReflection"] {
                if !boolish(&b, key, true)? {
                    self.features.unsupported(&format!("{key} false"), &b.what);
                }
            }
            let inherit = match (
                boolish(&b, "inheritRotation", true)?,
                boolish(&b, "inheritScale", true)?,
            ) {
                (true, true) => Inherit::Normal,
                (false, true) => Inherit::NoRotation,
                (true, false) => Inherit::NoScale,
                (false, false) => Inherit::OnlyTranslation,
            };
            let length = Fx(b.length("length", self.scale, ONE)?);
            let setup = self.local(
                b.obj("transform", format!("{} transform", b.what))?
                    .as_ref(),
            )?;
            self.bones.push(BoneData {
                name,
                parent,
                length,
                setup,
                inherit,
            });
        }
        Ok(())
    }

    /// Names each key of `o` outside `keys` as a feature, so a key this reader does not know is never lost unseen.
    pub(super) fn known(&mut self, o: &Obj, kind: &str, keys: &[&str]) {
        for (key, _) in &o.fields {
            if !keys.contains(&key.as_str()) {
                self.features
                    .unsupported(&format!("the {kind} key {key:?}"), &o.what);
            }
        }
    }

    fn slots(&mut self, arm: &Obj) -> Read<()> {
        for raw in arm.items("slot")? {
            let s = Obj::parse(raw.get(), "a slot")?;
            let name = s.str("name")?.unwrap_or_default();
            let s = Obj {
                what: format!("slot {name:?}"),
                ..s
            };
            self.known(
                &s,
                "slot",
                &[
                    "name",
                    "parent",
                    "displayIndex",
                    "color",
                    "blendMode",
                    "userData",
                ],
            );
            let bone = self.bone(&s.str("parent")?.unwrap_or_default())?;
            if s.str("blendMode")?.is_some_and(|m| m != "normal") {
                self.features.unsupported("blend modes", &s.what);
            }
            let index = s.int("displayIndex", 0)?;
            if index < -1 {
                return Err(ImportError::one(format!(
                    "{}: display index {index}",
                    s.what
                )));
            }
            self.shown.push(index);
            let color = self.color(s.obj("color", format!("{} color", s.what))?.as_ref())?;
            self.slots.push(SlotData {
                name,
                bone,
                color,
                attachment: None,
            });
        }
        Ok(())
    }

    /// A colour transform's multipliers (percent, default 100) as a colour; offsets are refused.
    pub(super) fn color(&mut self, c: Option<&Obj>) -> Read<Rgba> {
        let Some(c) = c else {
            return Ok(Rgba::new(255, 255, 255, 255));
        };
        if ["rO", "gO", "bO", "aO"].iter().any(|k| c.nonzero(k)) {
            self.features.unsupported("colour offsets", &c.what);
        }
        let byte = |key: &str| -> Read<u8> {
            let m = i64::from(c.num(key, ONE, 100 * ONE as i32)?);
            if !(0..=100 * ONE).contains(&m) {
                return Err(ImportError::one(format!(
                    "{} `{key}`: not 0 to 100",
                    c.what
                )));
            }
            Ok(((m * 255 + 50 * ONE) / (100 * ONE)) as u8)
        };
        Ok(Rgba::new(
            byte("rM")?,
            byte("gM")?,
            byte("bM")?,
            byte("aM")?,
        ))
    }
}
