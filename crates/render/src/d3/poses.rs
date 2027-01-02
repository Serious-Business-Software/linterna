//! The bones of one camera's draws. Characters that share a pose and a part of a model have them laid out once, and share
//! their place in the buffer too.

use super::models::{CachedSubmesh3d, LodView, ModelKey};
use super::skin::{SkinUniform3d, build_skin_uniform};
use game::d3::RiggedMesh3d;
use render_core::frame3d::{BoneMat3x4, Frame3d};
use render_core::view3d::Box3;
use std::collections::HashMap;

/// A part of a model in a pose: which of its parts, and which of the frame's palettes.
pub(super) type PoseKey = (ModelKey, usize, u32);

/// What is known of a part in a pose.
#[derive(Default)]
struct PosedPart {
    /// Where its bones are in the buffer. Nothing is there for a part that no draw needs.
    skin: Option<u32>,
    /// A box around it without morphs.
    around: Option<Box3>,
    /// The size of its largest bone.
    stretch: Option<f32>,
}

/// Palettes are numbered from 0 on. The first part of each of the first few has a fixed place, and the others are looked up.
#[derive(Default)]
struct PosedParts {
    first: Vec<Option<(ModelKey, usize, PosedPart)>>,
    other: HashMap<PoseKey, PosedPart>,
}

impl PosedParts {
    fn of(&mut self, key: PoseKey) -> &mut PosedPart {
        let (mesh, part, palette) = key;
        let i = palette as usize;
        if i < 64 {
            if i >= self.first.len() {
                self.first.resize_with(i + 1, || None);
            }
            let entry = self.first[i].get_or_insert_with(|| (mesh, part, PosedPart::default()));
            if (entry.0, entry.1) == (mesh, part) {
                return &mut entry.2;
            }
        }
        self.other.entry(key).or_default()
    }
}

#[derive(Default)]
pub(super) struct SkinBatch {
    /// What goes into the buffer.
    pub skins: Vec<SkinUniform3d>,
    /// How many times bones were laid out.
    pub laid_out: u32,
    parts: PosedParts,
    scratch: SkinUniform3d,
    in_scratch: Option<PoseKey>,
    /// The last mesh of the game with bones, which most often is the next one too. None is dropped within a frame.
    pub last_rig: Option<(RiggedMesh3d, ModelKey)>,
}

pub(super) fn bones_of(f3d: &Frame3d, palette: u32) -> &[BoneMat3x4] {
    let bones = f3d.skin_palettes.get(palette as usize);
    bones.map_or(&[], Vec::as_slice)
}

impl SkinBatch {
    /// The box around a part without morphs, if another draw in this pose has asked for it.
    pub fn known_box(&mut self, f3d: &Frame3d, key: PoseKey) -> Option<Box3> {
        let shared = f3d.shared_skin_palettes;
        shared.then(|| self.parts.of(key).around).flatten()
    }

    fn lay_out(&mut self, f3d: &Frame3d, key: PoseKey, part: &CachedSubmesh3d) {
        if self.in_scratch != Some(key) {
            self.scratch = build_skin_uniform(bones_of(f3d, key.2), &part.bone_palette);
            self.in_scratch = Some(key);
            self.laid_out += 1;
        }
    }

    /// A box around the part in its pose, with the weights of the morphs of this draw.
    pub fn around(
        &mut self,
        f3d: &Frame3d,
        key: PoseKey,
        part: &CachedSubmesh3d,
        morphs: &[(u16, f32)],
    ) -> Box3 {
        // A skeleton gives all its morphs, also those at rest.
        let plain = part.morph_targets.is_empty() || morphs.iter().all(|m| m.1 == 0.0);
        let shared = f3d.shared_skin_palettes && plain;
        if shared && let Some(around) = self.parts.of(key).around {
            return around;
        }
        self.lay_out(f3d, key, part);
        let around = part.moves.posed(&self.scratch, morphs);
        if shared {
            self.parts.of(key).around = Some(around);
        }
        around
    }

    /// The place of the bones in the buffer, for a part that is drawn.
    pub fn place(&mut self, f3d: &Frame3d, key: PoseKey, part: &CachedSubmesh3d) -> u32 {
        if f3d.shared_skin_palettes
            && let Some(place) = self.parts.of(key).skin
        {
            return place;
        }
        self.lay_out(f3d, key, part);
        let place = self.skins.len() as u32;
        self.skins.push(self.scratch);
        if f3d.shared_skin_palettes {
            self.parts.of(key).skin = Some(place);
        }
        place
    }
    /// The level of detail to draw the part with.
    pub fn level(
        &mut self,
        view: &LodView,
        f3d: &Frame3d,
        key: PoseKey,
        part: &CachedSubmesh3d,
        model: &[[f32; 4]; 4],
    ) -> usize {
        let bones = bones_of(f3d, key.2);
        if f3d.shared_skin_palettes && part.lods.len() > 1 {
            let stretch = &mut self.parts.of(key).stretch;
            return view.pick_with_stretch(part, model, bones, stretch);
        }
        view.pick(part, model, bones)
    }
}
