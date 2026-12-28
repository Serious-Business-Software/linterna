//! Which pipelines draw the surfaces of a camera's picture.

use super::models::{MeshJob, draw_mesh_pass};
use super::skin::{SkinnedJob, draw_skinned_pass};
use super::{DRAW_STRIDE, Renderer3d};
use game::d3::Primitive3d;
use wgpu::RenderPipeline;

/// Which of its pipelines a surface is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Look {
    Solid,
    Blend,
}

/// The pipelines for one look of every kind of surface. A kind has none before it is first drawn.
pub(super) struct SurfacePipes<'a> {
    pub shapes: [&'a RenderPipeline; 2],
    pub models: Option<[&'a [RenderPipeline; 4]; 2]>,
    pub skins: Option<[&'a [RenderPipeline; 2]; 2]>,
}

/// The surfaces of one camera's picture that hide what is behind them.
pub(super) struct Solids<'a> {
    pub shapes: &'a [(u32, Primitive3d, bool, bool)],
    pub terrain: &'a [super::terrain::TerrainJob],
    pub meshes: &'a [MeshJob],
    pub skins: &'a [SkinnedJob],
}

impl Renderer3d {
    pub(super) fn surface_pipes(&self, look: Look) -> SurfacePipes<'_> {
        let shapes = match look {
            Look::Solid => [&self.solid_cull, &self.solid_nocull],
            Look::Blend => [&self.blend_cull, &self.blend_nocull],
        };
        let models = self.model_pipes.as_ref().map(|p| match look {
            Look::Solid => [&p.solid_cull, &p.solid_nocull],
            Look::Blend => [&p.blend_cull, &p.blend_nocull],
        });
        let skins = self.skin_pipes.as_ref().map(|p| match look {
            Look::Solid => [&p.solid_cull, &p.solid_nocull],
            Look::Blend => [&p.blend_cull, &p.blend_nocull],
        });
        SurfacePipes {
            shapes,
            models,
            skins,
        }
    }

    pub(super) fn draw_solids(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        solids: &Solids<'_>,
        look: Look,
    ) {
        let pipes = self.surface_pipes(look);
        for &(i, shape, dbl, _) in solids.shapes {
            let mesh = &self.primitives[&shape];
            pass.set_pipeline(pipes.shapes[usize::from(dbl)]);
            pass.set_bind_group(1, &self.draw_group, &[i * DRAW_STRIDE as u32]);
            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
        self.draw_ter(pass, solids.terrain, Some(pipes.shapes));
        if let Some(pipes) = pipes.models {
            for &job in solids.meshes {
                draw_mesh_pass(self, pass, job, pipes, true);
            }
        }
        if let Some(pipes) = pipes.skins {
            for &job in solids.skins {
                draw_skinned_pass(self, pass, job, pipes, true);
            }
        }
    }
}
