//! Clouds of splats that take the light of a scene or follow bones. All of it is made when a game first draws one.

use super::pipelines::Renderer3d;
use super::splat_facing::facing;
use super::splat_gpu::texture;
use super::splat_live_gpu::{LiveSplatGpu, extra_texels, splats_live_wgsl};
use super::splat_order::SplatPlaces;
use super::splat_pose::{Rows, from_capture};
use super::splats::CloudKey;
use crate::gpu::Gpu;
use assets3d::{SplatCloudAsset3d, SplatExtras3d, SplatFacing3d, SplatShine3d, SplatSkin3d};
use game::d3::SplatCloud3dId;
use std::collections::HashMap;

/// A draw id, and which of the clouds with that id. All cameras share a pose.
pub(super) type PoseKey = (u32, u32);

/// What to draw a cloud with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum How {
    Plain,
    /// Lit, where it was captured.
    Rest,
    Posed(PoseKey),
}

/// What is read from a pack for a cloud that is more than plain.
struct Extras {
    texture: wgpu::TextureView,
    /// For drawing it where it was captured.
    group: wgpu::BindGroup,
    skin: Option<SplatSkin3d>,
    /// Whether it has been said that a pose does nothing here.
    told: bool,
}

/// A cloud as its bones have it in this frame.
struct Posed {
    cloud: CloudKey,
    /// The pose it was made for, and how many splats of each block.
    pose: Vec<Rows>,
    keep: usize,
    places: SplatPlaces,
    bones: wgpu::Texture,
    group: wgpu::BindGroup,
    /// Different for each pose that was ever made, so that an order knows which one it is for.
    epoch: u64,
    /// Drawn in this frame.
    used: bool,
}

pub(super) struct LivePipes {
    gpu_side: LiveSplatGpu,
    pub picture: wgpu::RenderPipeline,
    /// Made when a posed cloud first casts a shadow, and for the first diagnostic capture of one.
    pub shadow: Option<wgpu::RenderPipeline>,
    pub diagnostic: Option<wgpu::RenderPipeline>,
    extras: HashMap<CloudKey, Extras>,
    poses: HashMap<PoseKey, Posed>,
    epoch: u64,
    messages: Vec<String>,
}

/// A cloud that a pose is for: its place in the pack, its splats at rest, and their texture.
pub(super) struct Rest<'a> {
    pub id: SplatCloud3dId,
    pub key: CloudKey,
    pub places: &'a SplatPlaces,
    pub texture: &'a wgpu::TextureView,
}

impl LivePipes {
    pub fn new(r: &Renderer3d, gpu: &Gpu) -> LivePipes {
        let layouts = [&r.frame_layout, &r.draw_layout, &r.shadow_layout];
        let gpu_side = LiveSplatGpu::new(&gpu.device, layouts, splats_live_wgsl());
        LivePipes {
            picture: gpu_side.picture(&gpu.device, r.hdr_format),
            shadow: None,
            diagnostic: None,
            gpu_side,
            extras: HashMap::new(),
            poses: HashMap::new(),
            epoch: 0,
            messages: Vec::new(),
        }
    }

    pub fn ensure_shadow(&mut self, gpu: &Gpu) {
        let make = || self.gpu_side.shadow(&gpu.device);
        self.shadow.get_or_insert_with(make);
    }

    pub fn ensure_diagnostic(&mut self, gpu: &Gpu) {
        let make = || self.gpu_side.diagnostic(&gpu.device);
        self.diagnostic.get_or_insert_with(make);
    }

    /// Reads what else a pack has for a cloud, once, and says what is wrong with it. The cloud is drawn without that.
    pub fn ensure(&mut self, gpu: &Gpu, rest: &Rest) {
        if self.extras.contains_key(&rest.key) {
            return;
        }
        let (id, count) = (rest.id, rest.places.len());
        let blob = id.pack.blobs[usize::from(id.index)];
        let (skin, told) = match SplatSkin3d::decode(blob, count) {
            Ok(skin) => (skin, false),
            Err(e) => {
                let line = format!(
                    "render: splat cloud {} does not follow its bones: {e}",
                    id.index
                );
                self.messages.push(line);
                (None, true)
            }
        };
        let mut facings = SplatFacing3d::decode(blob, count).unwrap_or_else(|e| {
            let line = format!(
                "render: splat cloud {} faces the way its splats lie: {e}",
                id.index
            );
            self.messages.push(line);
            Vec::new()
        });
        if let (true, Ok(cloud)) = (facings.is_empty(), SplatCloudAsset3d::decode(blob)) {
            facings = cloud.splats.iter().map(facing).collect();
        }
        let shines = SplatShine3d::decode(blob, count).unwrap_or_else(|e| {
            let line = format!("render: splat cloud {} is matt: {e}", id.index);
            self.messages.push(line);
            Vec::new()
        });
        let extras = SplatExtras3d {
            facings,
            shines,
            skin,
        };
        let texture = texture(gpu, extra_texels(&extras));
        let skin = extras.skin;
        let none = super::lighting::texture(gpu, [1, 1], wgpu::TextureUsages::empty());
        let none = none.create_view(&Default::default());
        let group = self
            .gpu_side
            .group(&gpu.device, [rest.texture, &texture, &none]);
        self.extras.insert(
            rest.key,
            Extras {
                texture,
                group,
                skin,
                told,
            },
        );
    }

    /// Moves a cloud by its bones, unless that is done, and says how to draw it: as at rest if it has none. `keep` is how
    /// many splats of each block must be right in [`Self::places`].
    pub fn pose(
        &mut self,
        gpu: &Gpu,
        rest: &Rest,
        (key, pose, keep): (PoseKey, &[Rows], Option<usize>),
    ) -> How {
        self.ensure(gpu, rest);
        let extras = self.extras.get_mut(&rest.key).expect("read just now");
        let Some(skin) = &extras.skin else {
            if !std::mem::replace(&mut extras.told, true) {
                self.messages.push(format!(
                    "render: splat cloud {} was packed without a skin, so a pose does not move it",
                    rest.id.index
                ));
            }
            return How::Plain;
        };
        let old = self.poses.remove(&key).filter(|p| p.cloud == rest.key);
        let mut posed = old.unwrap_or_else(|| {
            let size = [3 * skin.from_rest.len() as u32, 1];
            let bones = super::lighting::texture(gpu, size, wgpu::TextureUsages::COPY_DST);
            let view = bones.create_view(&Default::default());
            Posed {
                cloud: rest.key,
                pose: Vec::new(),
                keep: 0,
                places: SplatPlaces::default(),
                group: self
                    .gpu_side
                    .group(&gpu.device, [rest.texture, &extras.texture, &view]),
                bones,
                epoch: 0,
                used: true,
            }
        });
        posed.used = true;
        let keep = keep.unwrap_or(posed.keep);
        if posed.epoch == 0 || posed.pose != pose || posed.keep != keep {
            self.epoch += 1;
            (posed.epoch, posed.keep, posed.pose) = (self.epoch, keep, pose.to_vec());
            let bones = from_capture(skin, pose);
            rest.places.posed(skin, &bones, keep, &mut posed.places);
            let layout = wgpu::TexelCopyBufferLayout::default();
            let (to, size) = (posed.bones.as_image_copy(), posed.bones.size());
            gpu.queue
                .write_texture(to, bytemuck::cast_slice(&bones), layout, size);
        }
        self.poses.insert(key, posed);
        How::Posed(key)
    }

    /// The splats of a posed cloud, and which pose they are for.
    pub fn places(&self, key: PoseKey) -> Option<(&SplatPlaces, u64)> {
        self.poses.get(&key).map(|p| (&p.places, p.epoch))
    }

    pub fn group(&self, cloud: CloudKey, how: How) -> Option<&wgpu::BindGroup> {
        match how {
            How::Posed(key) => self.poses.get(&key).map(|p| &p.group),
            How::Plain | How::Rest => self.extras.get(&cloud).map(|e| &e.group),
        }
    }

    /// How often a cloud was moved by its bones since the start.
    pub fn count(&self) -> u64 {
        self.epoch
    }

    /// Forgets the poses that were not drawn in the last frame.
    pub fn begin_frame(&mut self) {
        self.poses.retain(|_, p| std::mem::take(&mut p.used));
    }

    pub fn take_messages(&mut self) -> Vec<String> {
        std::mem::take(&mut self.messages)
    }
}
