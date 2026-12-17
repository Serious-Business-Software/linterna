//! Spine slot and deform timelines (rules 10 and 31). Colour keys are absolute in Spine but
//! multiply the setup colour in Linterna, so each channel is divided by the setup channel (exact when it is 255, the
//! usual setup colour); a key brighter than its setup is refused. Deform keys of plain meshes are offsets from the
//! setup vertices in both formats; a weighted mesh's Spine deform holds one offset per bone influence rather than
//! per vertex, and is an unsupported feature.

use super::spine::{ONE, Reader};
use super::spine_anim::{Unit, key_time, over_setup};
use super::{ImportError, MAX_VERTICES, Obj, Read, hex_color, items, length};
use fixed::{Fx, Vec2Fx};
use serde_json::value::RawValue;
use skel::{Attachment, ColorChannel, Curve, DeformKey, Key, MeshVertices, Skin, Timeline};

/// A colour key's setup-relative value, refused when the key is brighter than the setup colour.
fn brighter(c: i64, setup: u8, what: &str) -> Read<i64> {
    if c > i64::from(setup) {
        return Err(ImportError::one(format!(
            "{what}: a colour key brighter than the setup colour"
        )));
    }
    Ok(over_setup(c, setup))
}

impl Reader<'_, '_, '_> {
    pub(super) fn slot_timelines(&mut self, a: &Obj, skins: &[Skin]) -> Read<Vec<Timeline>> {
        let mut out = Vec::new();
        if let Some(slots) = a.obj("slots", a.what.clone())? {
            for (slot_name, timelines) in &slots.fields {
                let slot = self.slot(slot_name)?;
                let what = format!("{} slot {slot_name:?}", a.what);
                for (kind, list) in Obj::parse(timelines.get(), what.clone())?.fields {
                    let list = items(list, &format!("{what} {kind}"))?;
                    out.extend(self.slot_timeline(slot, &kind, &list, &what)?);
                }
            }
        }
        out.extend(self.deform_timelines(a, skins)?);
        Ok(out)
    }

    pub(super) fn slot(&self, name: &str) -> Read<u16> {
        let i = self.slots.iter().position(|s| s.name == name);
        let i = i.ok_or_else(|| ImportError::one(format!("unknown slot {name:?}")))?;
        Ok(i as u16)
    }

    fn slot_timeline(
        &mut self,
        slot: u16,
        kind: &str,
        list: &[&RawValue],
        what: &str,
    ) -> Read<Vec<Timeline>> {
        let setup = self.slots[usize::from(slot)].color;
        let channels: &[(ColorChannel, u8)] = match kind {
            "attachment" => {
                let mut keys = Vec::new();
                for raw in list {
                    let k = Obj::parse(raw.get(), what)?;
                    keys.push((key_time(&k)?, k.de::<Option<String>>("name")?.flatten()));
                }
                return Ok(vec![Timeline::Attachment { slot, keys }]);
            }
            "rgba" => &[
                (ColorChannel::R, setup.r),
                (ColorChannel::G, setup.g),
                (ColorChannel::B, setup.b),
                (ColorChannel::A, setup.a),
            ],
            "rgb" => &[
                (ColorChannel::R, setup.r),
                (ColorChannel::G, setup.g),
                (ColorChannel::B, setup.b),
            ],
            "alpha" => &[(ColorChannel::A, setup.a)],
            "rgba2" | "rgb2" => {
                self.features.unsupported("dark colours", what);
                return Ok(Vec::new());
            }
            "sequence" => {
                self.features.unsupported("sequences", what);
                return Ok(Vec::new());
            }
            other => {
                return Err(ImportError::one(format!(
                    "{what}: unknown slot timeline {other:?}"
                )));
            }
        };
        let mut timelines: Vec<Vec<Key>> = vec![Vec::new(); channels.len()];
        for raw in list {
            let k = Obj::parse(raw.get(), what)?;
            let time_us = key_time(&k)?;
            let bytes = match kind {
                "alpha" => vec![self.field(&k, "value", Unit::Color(255), 0)?],
                _ => {
                    let text = k.str("color")?.unwrap_or_else(|| "ffffffff".into());
                    let text = if kind == "rgb" && text.len() == 6 {
                        format!("{text}ff")
                    } else {
                        text
                    };
                    let c = hex_color(&text)
                        .ok_or_else(|| ImportError::one(format!("{what}: a bad colour")))?;
                    [c.r, c.g, c.b, c.a]
                        .iter()
                        .take(channels.len())
                        .map(|b| i64::from(*b))
                        .collect()
                }
            };
            for (i, (&(_, s), value)) in channels.iter().zip(bytes).enumerate() {
                let value = brighter(value, s, what)?;
                timelines[i].push(Key {
                    time_us,
                    value,
                    curve: self.curve(&k, i, Unit::Color(s))?,
                });
            }
        }
        let mut out = Vec::new();
        for ((channel, _), mut keys) in channels.iter().zip(timelines) {
            if let Some(last) = keys.last_mut() {
                last.curve = Curve::Linear;
            }
            out.push(Timeline::Color {
                slot,
                channel: *channel,
                keys,
            });
        }
        Ok(out)
    }

    fn deform_timelines(&mut self, a: &Obj, skins: &[Skin]) -> Read<Vec<Timeline>> {
        let mut out = Vec::new();
        let Some(by_skin) = a.obj("attachments", a.what.clone())? else {
            return Ok(out);
        };
        for (skin_name, by_slot) in &by_skin.fields {
            let skin = skins.iter().position(|s| &s.name == skin_name);
            let skin = skin.ok_or_else(|| {
                ImportError::one(format!("{}: unknown skin {skin_name:?}", a.what))
            })?;
            for (slot_name, by_name) in Obj::parse(by_slot.get(), a.what.clone())?.fields {
                let slot = self.slot(&slot_name)?;
                for (name, kinds) in Obj::parse(by_name.get(), a.what.clone())?.fields {
                    let what = format!("{} deform of {name:?} on slot {slot_name:?}", a.what);
                    let kinds = Obj::parse(kinds.get(), what.clone())?;
                    for (kind, _) in &kinds.fields {
                        match kind.as_str() {
                            "deform" => {}
                            "sequence" => {
                                self.features.unsupported("sequences", &what);
                            }
                            other => {
                                return Err(ImportError::one(format!(
                                    "{what}: unknown timeline {other:?}"
                                )));
                            }
                        }
                    }
                    if kinds.raw("deform").is_none() {
                        continue;
                    }
                    let n = match skins[skin].attachments.get(&(slot, name.clone())) {
                        Some(Attachment::Mesh {
                            vertices: MeshVertices::Plain(v),
                            ..
                        }) => v.len(),
                        Some(Attachment::Mesh { .. }) => {
                            self.features.unsupported("weighted mesh deforms", &what);
                            continue;
                        }
                        Some(Attachment::BoundingBox { .. }) => {
                            self.features.unsupported("bounding box deforms", &what);
                            continue;
                        }
                        Some(_) => {
                            return Err(ImportError::one(format!(
                                "{what}: no such mesh, the attachment is a region or point"
                            )));
                        }
                        None => {
                            self.features
                                .unsupported("deforms of attachments not imported", &what);
                            continue;
                        }
                    };
                    if n > MAX_VERTICES {
                        return Err(ImportError::one(format!(
                            "{what}: more than {MAX_VERTICES} vertices"
                        )));
                    }
                    let deform = kinds.items("deform")?;
                    self.features
                        .spend_offsets(n.saturating_mul(deform.len()), &what)?;
                    let mut keys = Vec::new();
                    for raw in deform {
                        let k = Obj::parse(raw.get(), what.clone())?;
                        let mut floats = vec![0i32; n * 2];
                        let start = usize::try_from(k.int("offset", 0)?).unwrap_or(usize::MAX);
                        for (i, v) in k.list("vertices")?.iter().enumerate() {
                            let slot = start.checked_add(i).and_then(|j| floats.get_mut(j));
                            let slot = slot.ok_or_else(|| {
                                ImportError::one(format!("{what}: too many offsets"))
                            })?;
                            *slot = length(v, self.scale, ONE, &what)?;
                        }
                        let offsets = floats
                            .chunks(2)
                            .map(|p| Vec2Fx::new(Fx(p[0]), Fx(p[1])))
                            .collect();
                        keys.push(DeformKey {
                            time_us: key_time(&k)?,
                            offsets,
                            curve: self.curve(&k, 0, Unit::Fraction)?,
                        });
                    }
                    if let Some(last) = keys.last_mut() {
                        last.curve = Curve::Linear;
                    }
                    out.push(Timeline::Deform {
                        slot,
                        skin: skin as u16,
                        attachment: name,
                        keys,
                    });
                }
            }
        }
        Ok(out)
    }
}
