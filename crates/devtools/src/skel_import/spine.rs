//! The Spine JSON reader (rules 3 and 31), written from Esoteric Software's public description of the JSON export
//! format and from exports made for this project's tests; no Spine runtime code was consulted. It reads exports
//! of Spine 4.1 to 4.3, whose world is y-up with counterclockwise degrees like Linterna's, so positions and angles
//! carry over unchanged; lengths are multiplied by the asset scale.

use super::{Features, ImportError, Imported, Obj, Read, hex_color};
use fixed::Fx;
use game::Rgba;
use skel::{BoneData, EventData, IkData, Inherit, Local, SkeletonData, Skin, SlotData};
use std::collections::BTreeMap;

const DEG: i64 = 65536;
const ONE: i64 = 65536;

/// Reads a Spine JSON export as the skeleton `name`, with lengths multiplied by `scale` (exact decimal text, such
/// as `"0.015625"`). `ignore` lists unsupported features to drop with a warning instead of refusing them.
pub fn import(
    text: &str,
    name: &str,
    scale: &str,
    ignore: &[String],
) -> Result<Imported, ImportError> {
    let file = Obj::parse(text, "the export")?;
    let mut features = Features::new(ignore);
    let mut r = Reader {
        scale,
        features: &mut features,
        bones: Vec::new(),
        slots: Vec::new(),
    };
    let version = match file.obj("skeleton", "the skeleton header")? {
        Some(header) => header.str("spine")?.unwrap_or_default(),
        None => String::new(),
    };
    let known = ["4.1.", "4.2.", "4.3."];
    if !known.iter().any(|v| version.starts_with(v)) {
        return Err(ImportError::one(format!(
            "Spine version {version:?}: only 4.1 to 4.3 are read"
        )));
    }
    r.bones(&file)?;
    r.slots(&file)?;
    let ik = r.ik(&file)?;
    if file.raw("skins").is_some() {
        return Err(ImportError::one("skins are not read yet"));
    }
    let events = r.events(&file)?;
    for (key, feature) in [
        ("transform", "transform constraints"),
        ("path", "path constraints"),
        ("physics", "physics constraints"),
    ] {
        for c in file.list(key)? {
            let c = Obj::parse(c.get(), feature)?;
            r.features
                .unsupported(feature, &c.str("name")?.unwrap_or_default());
        }
    }
    if file.raw("animations").is_some() {
        return Err(ImportError::one("animations are not read yet"));
    }
    let data = SkeletonData {
        name: name.to_string(),
        bones: std::mem::take(&mut r.bones),
        slots: std::mem::take(&mut r.slots),
        skins: vec![Skin {
            name: "default".to_string(),
            attachments: BTreeMap::new(),
        }],
        animations: Vec::new(),
        ik,
        events,
        source: Some(format!("spine {version}")),
        fingerprint: 0,
    };
    let imported = features.finish(data.to_json())?;
    SkeletonData::from_json(&imported.json, &|_| true)
        .map_err(|e| ImportError::one(e.to_string()))?;
    Ok(imported)
}

struct Reader<'s, 'f, 'i> {
    scale: &'s str,
    features: &'f mut Features<'i>,
    bones: Vec<BoneData>,
    slots: Vec<SlotData>,
}

fn index_of<T>(list: &[T], name: &str, of: impl Fn(&T) -> &str, what: &str) -> Read<u16> {
    let i = list.iter().position(|x| of(x) == name);
    let i = i.ok_or_else(|| ImportError::one(format!("unknown {what} {name:?}")))?;
    Ok(i as u16)
}

impl Reader<'_, '_, '_> {
    fn bone(&self, name: &str) -> Read<u16> {
        index_of(&self.bones, name, |b| &b.name, "bone")
    }

    fn color(&mut self, o: &Obj, key: &str) -> Read<Rgba> {
        let text = o.str(key)?.unwrap_or_else(|| "ffffffff".to_string());
        hex_color(&text)
            .ok_or_else(|| ImportError::one(format!("{} `{key}`: not RRGGBBAA", o.what)))
    }

    fn local(&self, o: &Obj) -> Read<Local> {
        Ok(Local {
            x: Fx(o.length("x", self.scale, ONE)?),
            y: Fx(o.length("y", self.scale, ONE)?),
            rotation: Fx(o.num("rotation", DEG, 0)?),
            scale_x: Fx(o.num("scaleX", ONE, ONE as i32)?),
            scale_y: Fx(o.num("scaleY", ONE, ONE as i32)?),
            shear_x: Fx(o.num("shearX", DEG, 0)?),
            shear_y: Fx(o.num("shearY", DEG, 0)?),
        })
    }

    fn bones(&mut self, file: &Obj) -> Read<()> {
        for raw in file.list("bones")? {
            let b = Obj::parse(raw.get(), "a bone")?;
            let name = b.str("name")?.unwrap_or_default();
            let b = Obj {
                what: format!("bone {name:?}"),
                ..b
            };
            let parent = b.str("parent")?.map(|p| self.bone(&p)).transpose()?;
            let mode = b
                .str("inherit")?
                .or(b.str("transform")?)
                .unwrap_or_default();
            let inherit = match mode.as_str() {
                "" | "normal" => Inherit::Normal,
                "onlyTranslation" => Inherit::OnlyTranslation,
                "noRotationOrReflection" => Inherit::NoRotation,
                "noScale" => Inherit::NoScale,
                "noScaleOrReflection" => {
                    self.features.unsupported("noScaleOrReflection", &b.what);
                    Inherit::Normal
                }
                other => {
                    return Err(ImportError::one(format!(
                        "{}: unknown inherit {other:?}",
                        b.what
                    )));
                }
            };
            if b.flag("skin", false)? {
                self.features.unsupported("skin bones", &b.what);
            }
            let (length, setup) = (Fx(b.length("length", self.scale, ONE)?), self.local(&b)?);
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

    fn slots(&mut self, file: &Obj) -> Read<()> {
        for raw in file.list("slots")? {
            let s = Obj::parse(raw.get(), "a slot")?;
            let name = s.str("name")?.unwrap_or_default();
            let s = Obj {
                what: format!("slot {name:?}"),
                ..s
            };
            let bone = self.bone(&s.str("bone")?.unwrap_or_default())?;
            if s.raw("dark").is_some() {
                self.features.unsupported("dark colours", &s.what);
            }
            if s.str("blend")?.is_some_and(|b| b != "normal") {
                self.features.unsupported("blend modes", &s.what);
            }
            let color = self.color(&s, "color")?;
            self.slots.push(SlotData {
                name,
                bone,
                color,
                attachment: s.str("attachment")?,
            });
        }
        Ok(())
    }

    fn ik(&mut self, file: &Obj) -> Read<Vec<IkData>> {
        let mut out = Vec::new();
        for raw in file.list("ik")? {
            let k = Obj::parse(raw.get(), "an IK constraint")?;
            let name = k.str("name")?.unwrap_or_default();
            let k = Obj {
                what: format!("IK constraint {name:?}"),
                ..k
            };
            for (key, feature) in [
                ("stretch", "ik stretch"),
                ("compress", "ik compress"),
                ("skin", "skin bones"),
            ] {
                if k.flag(key, false)? {
                    self.features.unsupported(feature, &k.what);
                }
            }
            if k.num("softness", ONE, 0)? != 0 {
                self.features.unsupported("ik softness", &k.what);
            }
            let names: Vec<String> = k.de("bones")?.unwrap_or_default();
            let bones = names
                .iter()
                .map(|b| self.bone(b))
                .collect::<Read<Vec<u16>>>()?;
            let target = self.bone(&k.str("target")?.unwrap_or_default())?;
            let mix = Fx(k.num("mix", ONE, ONE as i32)?);
            let bend_positive = k.flag("bendPositive", true)?;
            out.push((
                k.num("order", 1, 0)?,
                IkData {
                    name,
                    bones,
                    target,
                    mix,
                    bend_positive,
                },
            ));
        }
        out.sort_by_key(|(order, _)| *order);
        Ok(out.into_iter().map(|(_, k)| k).collect())
    }

    fn events(&mut self, file: &Obj) -> Read<Vec<EventData>> {
        let Some(events) = file.obj("events", "the events")? else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for (name, e) in &events.fields {
            let e = Obj::parse(e.get(), format!("event {name:?}"))?;
            let int = e.num("int", 1, 0)?;
            out.push(EventData {
                name: name.clone(),
                int,
                string: e.str("string")?.filter(|s| !s.is_empty()),
            });
        }
        Ok(out)
    }
}
