use crate::animation::{
    RawClipAsset3d, RawInterp3d, RawTangentData3d, RawTrackKind3d, SkinBindAsset3d,
};
use crate::extract::{ColliderTag3d, ModelSimData};
use crate::forward::AuthoredForward;
use crate::material::MaterialAsset3d;
use crate::model::ModelAsset3d;
use crate::verts::{L3D_MAGIC, SubmeshAsset3d};
use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use game::d3::AlphaMode3d;
use sha2::{Digest, Sha256};

pub(crate) struct Enc(pub Vec<u8>);

impl Enc {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn fx(&mut self, v: Fx) {
        self.i32(v.0);
    }
    pub fn vec3(&mut self, v: Vec3Fx) {
        self.fx(v.x);
        self.fx(v.y);
        self.fx(v.z);
    }
    pub fn quat(&mut self, q: QuatFx) {
        for c in q.components_q30() {
            self.i32(c);
        }
    }
    pub fn aff(&mut self, a: Affine3) {
        for c in a.cols {
            self.vec3(c);
        }
        self.vec3(a.translation);
    }
    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.0.extend_from_slice(b);
    }
    pub fn opt<T>(&mut self, o: Option<T>, f: impl FnOnce(&mut Self, T)) {
        match o {
            Some(v) => {
                self.u8(1);
                f(self, v);
            }
            None => self.u8(0),
        }
    }
    pub fn vec<T>(&mut self, xs: &[T], mut f: impl FnMut(&mut Self, &T)) {
        self.u32(xs.len() as u32);
        for x in xs {
            f(self, x);
        }
    }
}

fn enc_td(e: &mut Enc, d: &RawTangentData3d) {
    match d {
        RawTangentData3d::Vec3(v) => {
            e.u8(0);
            e.vec(v, |e, x| e.vec3(*x));
        }
        RawTangentData3d::Quat4(v) => {
            e.u8(1);
            e.vec(v, |e, x| {
                for &c in x {
                    e.i32(c);
                }
            });
        }
        RawTangentData3d::Weights(v) => {
            e.u8(2);
            e.vec(v, |e, x| e.fx(*x));
        }
    }
}

pub(crate) fn enc_sim(e: &mut Enc, sim: &ModelSimData) {
    e.u8(match sim.authored_forward {
        AuthoredForward::PosZ => 0,
        AuthoredForward::NegZ => 1,
        AuthoredForward::PosX => 2,
        AuthoredForward::NegX => 3,
    });
    e.vec3(sim.bounds.min);
    e.vec3(sim.bounds.max);
    e.vec(&sim.sockets, |e, s| {
        e.str(&s.name);
        e.opt(s.bone, Enc::u16);
        e.vec3(s.local_pos);
        e.quat(s.local_rot);
    });
    e.vec(&sim.equipment_sets, |e, q| {
        e.str(&q.id);
        e.vec(&q.parts, |e, p| e.str(p));
        e.u8(q.group);
    });
    e.bytes(&sim.submesh_groups);
    e.vec(&sim.colliders, |e, c| {
        e.str(&c.name);
        e.u8(match c.kind {
            ColliderTag3d::Convex => 0,
            ColliderTag3d::TriMesh => 1,
            ColliderTag3d::Trigger => 2,
        });
        e.vec3(c.aabb.min);
        e.vec3(c.aabb.max);
        e.vec(&c.hull_points, |e, p| e.vec3(*p));
    });
}

fn enc_w3(e: &mut Enc, xs: &[[u32; 3]]) {
    e.vec(xs, |e, a| {
        e.u32(a[0]);
        e.u32(a[1]);
        e.u32(a[2]);
    });
}

fn enc_submesh(e: &mut Enc, sm: &SubmeshAsset3d) {
    e.str(&sm.name);
    e.opt(sm.part_order, Enc::u32);
    e.u8(sm.group);
    e.opt(sm.material, Enc::u16);
    e.opt(sm.skin, Enc::u16);
    e.vec(&sm.bone_palette, |e, b| e.u16(*b));
    e.u32(sm.vertices.len() as u32);
    e.0.extend_from_slice(bytemuck::cast_slice(&sm.vertices));
    e.vec(&sm.indices, |e, i| e.u32(*i));
    e.vec(&sm.morph_targets, |e, mt| {
        e.str(&mt.name);
        enc_w3(e, &mt.pos_deltas);
        enc_w3(e, &mt.normal_deltas);
        enc_w3(e, &mt.tangent_deltas);
    });
    e.vec(&sm.default_morph_weights, |e, w| e.fx(*w));
}

pub(crate) fn enc_mat(e: &mut Enc, m: &MaterialAsset3d) {
    for b in [
        m.base_color.r,
        m.base_color.g,
        m.base_color.b,
        m.base_color.a,
        m.metallic,
        m.roughness,
        m.emissive.r,
        m.emissive.g,
        m.emissive.b,
        m.emissive.a,
    ] {
        e.u8(b);
    }
    e.fx(m.emissive_strength);
    match m.alpha_mode {
        AlphaMode3d::Opaque => e.u8(0),
        AlphaMode3d::Mask { cutoff } => {
            e.u8(1);
            e.u8(cutoff);
        }
        AlphaMode3d::Blend => e.u8(2),
    }
    e.u8(u8::from(m.double_sided));
    e.u8(u8::from(m.unlit));
    e.fx(m.uv_transform.offset.x);
    e.fx(m.uv_transform.offset.y);
    e.fx(m.uv_transform.scale.x);
    e.fx(m.uv_transform.scale.y);
    e.fx(m.uv_transform.rotation);
    e.u32(m.uv_transform.tex_coord);
    for t in [
        m.base_color_tex,
        m.normal_tex,
        m.metallic_roughness_tex,
        m.occlusion_tex,
        m.emissive_tex,
    ] {
        e.opt(t, Enc::u32);
    }
}

pub(crate) fn enc_skin(e: &mut Enc, s: &SkinBindAsset3d) {
    e.str(&s.name);
    e.aff(s.root_transform);
    e.vec(&s.joints, |e, j| {
        e.str(&j.name);
        e.opt(j.parent, Enc::u16);
        e.vec3(j.rest_pos);
        e.quat(j.rest_rot);
        e.vec3(j.rest_scale);
        e.aff(j.inverse_bind);
    });
}

pub(crate) fn enc_clip(e: &mut Enc, c: &RawClipAsset3d, sim0: bool) {
    e.str(&c.name);
    e.u64(c.duration_us);
    e.vec(&c.tracks, |e, t| {
        e.u16(t.joint);
        e.u8(match t.interp {
            RawInterp3d::Step => 0,
            RawInterp3d::Linear => 1,
            RawInterp3d::CubicSpline => 2,
        });
        if sim0 {
            crate::l3d2_sim::enc_times(e, &t.times_us);
        } else {
            e.vec(&t.times_us, |e, u| e.u64(*u));
        }
        match &t.values {
            RawTrackKind3d::Translation(v) => {
                e.u8(0);
                e.vec(v, |e, x| e.vec3(*x));
            }
            RawTrackKind3d::Rotation(v) => {
                e.u8(1);
                if sim0 {
                    e.vec(v, |e, q| {
                        e.0.extend_from_slice(&crate::l3d2_sim::pack_quat_s3(*q))
                    });
                } else {
                    e.vec(v, |e, x| e.quat(*x));
                }
            }
            RawTrackKind3d::Scale(v) => {
                e.u8(2);
                e.vec(v, |e, x| e.vec3(*x));
            }
            RawTrackKind3d::Weights { targets, values } => {
                e.u8(3);
                e.u16(*targets);
                e.vec(values, |e, x| e.fx(*x));
            }
        }
        e.opt(t.tangents.as_ref(), |e, tg| {
            enc_td(e, &tg.in_tangent);
            enc_td(e, &tg.out_tangent);
        });
    });
    e.vec(&c.events, |e, ev| {
        e.u64(ev.time_us);
        e.str(&ev.name);
    });
}

impl ModelAsset3d {
    pub fn encode_l3d(&self) -> Vec<u8> {
        let mut e = Enc(Vec::with_capacity(1024));
        e.0.extend_from_slice(&L3D_MAGIC);
        e.u32(1);
        e.0.extend_from_slice(&self.fingerprint);
        enc_sim(&mut e, &self.sim);
        e.vec(&self.submeshes, enc_submesh);
        e.vec(&self.materials, enc_mat);
        e.vec(&self.textures, |e, t| {
            e.u32(t.width);
            e.u32(t.height);
            e.bytes(&t.rgba);
        });
        e.vec(&self.skins, enc_skin);
        e.vec(&self.clips, |e, c| enc_clip(e, c, false));
        let digest: [u8; 32] = Sha256::digest(&e.0).into();
        e.0.extend_from_slice(&digest);
        e.0
    }
}
