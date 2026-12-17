//! DragonBones skins, image displays and IK constraints (rules 9, 17 and 31). A slot shows a display by its index
//! in the slot's display list; Linterna names attachments, so each display is named after the default skin's display
//! at the same index, and switching skins swaps what each index shows. An image display's size is not in the export,
//! so the caller's `size` gives it from the image file.

use super::dragonbones::{Reader, boolish, fit};
use super::{ImportError, Obj, Read};
use fixed::{Fx, Vec2Fx, decimal_product_scaled};
use game::Rgba;
use skel::{Attachment, IkData, Skin, SpriteRef};
use std::collections::{BTreeMap, BTreeSet};

const ONE: i64 = 65536;

/// The default skin's display names by (slot, display index).
pub(super) type Names = BTreeMap<(u16, i32), String>;

/// The display keys this reader reads or knows to be the editor's own (`edges`, `userEdges`, `width` and `height`
/// of a mesh, a bounding box's `color`, `userData`); any other is named as a feature.
const DISPLAY_KEYS: [&str; 20] = [
    "name",
    "type",
    "path",
    "transform",
    "pivot",
    "vertices",
    "uvs",
    "triangles",
    "weights",
    "slotPose",
    "bonePose",
    "edges",
    "userEdges",
    "width",
    "height",
    "share",
    "inheritFFD",
    "subType",
    "color",
    "userData",
];

/// The name of display `at` (slot, index): the first skin, default first, that fills an index names it, with
/// `#index` added when another index of the slot already has that name (the same image shown at two indexes).
/// `taken` holds every (slot, name) given so far.
fn unique_name(
    names: &mut Names,
    taken: &mut BTreeSet<(u16, String)>,
    at: (u16, i32),
    own: &str,
) -> String {
    if let Some(name) = names.get(&at) {
        return name.clone();
    }
    let name = if taken.contains(&(at.0, own.to_string())) {
        format!("{own}#{}", at.1)
    } else {
        own.to_string()
    };
    names.insert(at, name.clone());
    taken.insert((at.0, name.clone()));
    name
}

impl Reader<'_, '_, '_> {
    /// The skins, and the default skin's display names by (slot, display index). A display of another skin is
    /// keyed by the default skin's name at the same index, so switching skins swaps what each index shows.
    pub(super) fn skins(&mut self, arm: &Obj) -> Read<(Vec<Skin>, Names)> {
        let mut parsed = Vec::new();
        for raw in arm.items("skin")? {
            let s = Obj::parse(raw.get(), "a skin")?;
            let name = s
                .str("name")?
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "default".to_string());
            let what = format!("skin {name:?}");
            parsed.push((name, Obj { what, ..s }));
        }
        let first = parsed
            .iter()
            .position(|(name, _)| name == "default")
            .unwrap_or(0);
        if first < parsed.len() {
            let default = parsed.remove(first);
            parsed.insert(0, default);
        }
        let (mut names, mut taken) = (BTreeMap::new(), BTreeSet::new());
        let mut skins = Vec::new();
        for (i, (name, s)) in parsed.iter().enumerate() {
            let mut attachments = BTreeMap::new();
            for raw in s.items("slot")? {
                let entry = Obj::parse(raw.get(), format!("a slot of {}", s.what))?;
                let slot_name = entry.str("name")?.unwrap_or_default();
                let slot = self.slots.iter().position(|x| x.name == slot_name);
                let slot = slot.ok_or_else(|| {
                    ImportError::one(format!("{}: unknown slot {slot_name:?}", s.what))
                })? as u16;
                for (index, d) in entry.items("display")?.into_iter().enumerate() {
                    let d = Obj::parse(
                        d.get(),
                        format!("display {index} of slot {slot_name:?} in {}", s.what),
                    )?;
                    let own = d.str("name")?.unwrap_or_default();
                    let key = unique_name(&mut names, &mut taken, (slot, index as i32), &own);
                    let place = self.display_matrix(&d)?.0;
                    // A deform names its display by its own name; the first of two such names keeps it.
                    let entry = self.displays.entry((i as u16, slot, own));
                    entry.or_insert((key.clone(), place));
                    if let Some(a) = self.display(&d)? {
                        self.known(&d, "display", &DISPLAY_KEYS);
                        attachments.insert((slot, key), a);
                    }
                }
            }
            let name = name.clone();
            skins.push(Skin { name, attachments });
        }
        if skins.is_empty() {
            skins.push(Skin {
                name: "default".to_string(),
                attachments: BTreeMap::new(),
            });
        }
        Ok((skins, names))
    }

    fn display(&mut self, d: &Obj) -> Read<Option<Attachment>> {
        let kind = d.str("type")?.unwrap_or_else(|| "image".to_string());
        let refused = match kind.as_str() {
            "image" => return self.image(d).map(Some),
            "mesh" if d.raw("share").is_some() => "linked meshes",
            "mesh" => return self.mesh(d),
            "boundingBox" if d.str("subType")?.is_some_and(|t| t == "polygon") => {
                return self.polygon(d).map(Some);
            }
            "boundingBox" => "rectangle and ellipse bounding boxes",
            "armature" => "armature displays",
            "path" => "path displays",
            other => {
                return Err(ImportError::one(format!(
                    "{}: unknown type {other:?}",
                    d.what
                )));
            }
        };
        self.features.unsupported(refused, &d.what);
        Ok(None)
    }

    fn image(&mut self, d: &Obj) -> Read<Attachment> {
        let path = d.str("path")?.or(d.str("name")?).unwrap_or_default();
        if let Some(p) = d.obj("pivot", format!("{} pivot", d.what))?
            && (p.num("x", ONE, (ONE / 2) as i32)? != (ONE / 2) as i32
                || p.num("y", ONE, (ONE / 2) as i32)? != (ONE / 2) as i32)
        {
            self.features.unsupported("off-centre pivots", &d.what);
        }
        let (w, h) = (self.size)(&path)
            .ok_or_else(|| ImportError::one(format!("{}: no size for image {path:?}", d.what)))?;
        let half = |n: u32| -> Read<Fx> {
            let v = decimal_product_scaled(&n.to_string(), self.scale, ONE / 2);
            Ok(Fx(fit(
                v.map_err(|e| ImportError::one(format!("{}: {e:?}", d.what)))?,
                &d.what,
            )?))
        };
        Ok(Attachment::Region {
            sprite: SpriteRef::unbound(&path),
            frame: 0,
            local: self.local(
                d.obj("transform", format!("{} transform", d.what))?
                    .as_ref(),
            )?,
            half: Vec2Fx::new(half(w)?, half(h)?),
            color: Rgba::new(255, 255, 255, 255),
        })
    }

    pub(super) fn ik(&mut self, arm: &Obj) -> Read<Vec<IkData>> {
        let mut out = Vec::new();
        for raw in arm.items("ik")? {
            let k = Obj::parse(raw.get(), "an IK constraint")?;
            let name = k.str("name")?.unwrap_or_default();
            let k = Obj {
                what: format!("IK constraint {name:?}"),
                ..k
            };
            let bone = self.bone(&k.str("bone")?.unwrap_or_default())?;
            let bones = match k.int("chain", 0)? {
                0 => vec![bone],
                1 => match self.bones[usize::from(bone)].parent {
                    Some(parent) => vec![parent, bone],
                    None => {
                        return Err(ImportError::one(format!(
                            "{}: a chain of 1, but its bone has no parent",
                            k.what
                        )));
                    }
                },
                n if n < 0 => {
                    return Err(ImportError::one(format!("{}: a chain of {n}", k.what)));
                }
                _ => {
                    self.features
                        .unsupported("IK chains of more than two bones", &k.what);
                    self.dropped_ik.push(name);
                    continue;
                }
            };
            let target = self.bone(&k.str("target")?.unwrap_or_default())?;
            let mix = Fx(k.num("weight", ONE, ONE as i32)?);
            let bend_positive = !boolish(&k, "bendPositive", true)?;
            out.push(IkData {
                name,
                bones,
                target,
                mix,
                bend_positive,
            });
        }
        Ok(out)
    }

    /// Sets each slot's setup attachment from its display index (-1 shows nothing, as does a display dropped
    /// because its feature is ignored).
    pub(super) fn attach(&mut self, names: &Names, default: &Skin) -> Read<()> {
        for (slot, index) in std::mem::take(&mut self.shown).into_iter().enumerate() {
            if index == -1 {
                continue;
            }
            // An index past every skin's displays shows nothing, as in DragonBones.
            let Some(name) = names.get(&(slot as u16, index)).cloned() else {
                continue;
            };
            let kept = default
                .attachments
                .contains_key(&(slot as u16, name.clone()));
            self.slots[slot].attachment = kept.then_some(name);
        }
        Ok(())
    }
}
