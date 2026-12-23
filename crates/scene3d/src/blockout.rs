//! Greybox architectural blockout builders emitting convex box/ramp/cylinder nodes with colliders.

use crate::format::{ColliderKindDoc, MaterialDoc, NodeMeta, NodePayload, PrimitiveKind};
use crate::{Node3dId, Scene3d, Scene3dError, Transform3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};

/// Composes architectural greybox volumes inside a [`Scene3d`] with matched static colliders.
pub struct BlockoutBuilder<'a> {
    scene: &'a mut Scene3d,
    prefix: String,
    material: MaterialDoc,
    parent: Option<Node3dId>,
    next_seq: u32,
}

impl<'a> BlockoutBuilder<'a> {
    pub fn new(scene: &'a mut Scene3d, prefix: impl Into<String>) -> Self {
        Self {
            scene,
            prefix: prefix.into(),
            material: MaterialDoc {
                base_color: [168, 172, 178, 255],
                metallic: 0,
                roughness: 192,
                shading: None,
                double_sided: false,
            },
            parent: None,
            next_seq: 0,
        }
    }

    pub fn with_material(mut self, material: MaterialDoc) -> Self {
        self.material = material;
        self
    }

    pub fn with_parent(mut self, parent: Node3dId) -> Self {
        self.parent = Some(parent);
        self
    }

    fn spawn_prim(
        &mut self,
        tag: &str,
        pos: Vec3Fx,
        rot: QuatFx,
        scale: Vec3Fx,
        shape: PrimitiveKind,
    ) -> Result<Node3dId, Scene3dError> {
        let seq = self.next_seq;
        self.next_seq += 1;
        let name = format!("{}.{tag}_{seq}", self.prefix);
        let tr = Transform3d { pos, rot, scale };
        let id = match self.parent {
            Some(p) => self.scene.spawn_child(p, name, tr)?,
            None => self.scene.spawn(name, tr)?,
        };
        let meta = NodeMeta {
            payload: Some(NodePayload::Primitive { shape, size: None }),
            material: Some(self.material.clone()),
            collider: Some(ColliderKindDoc::Static),
        };
        self.scene.set_meta(id, meta)?;
        Ok(id)
    }

    /// Builds a hollow box room (`floor` + 4 perimeter walls) centered horizontally at `center` with base at `center.y`.
    pub fn room_shell(
        &mut self,
        center: Vec3Fx,
        size: Vec3Fx,
        t: Fx,
    ) -> Result<Vec<Node3dId>, Scene3dError> {
        let (hx, hy, hz, ht) = (
            size.x.div(Fx::from_int(2)),
            size.y.div(Fx::from_int(2)),
            size.z.div(Fx::from_int(2)),
            t.div(Fx::from_int(2)),
        );
        let y_mid = center.y + hy;
        let floor = self.spawn_prim(
            "floor",
            Vec3Fx::new(center.x, center.y - ht, center.z),
            QuatFx::IDENTITY,
            Vec3Fx::new(size.x, t, size.z),
            PrimitiveKind::Box,
        )?;
        let n = self.spawn_prim(
            "wall_n",
            Vec3Fx::new(center.x, y_mid, center.z - hz + ht),
            QuatFx::IDENTITY,
            Vec3Fx::new(size.x, size.y, t),
            PrimitiveKind::Box,
        )?;
        let s = self.spawn_prim(
            "wall_s",
            Vec3Fx::new(center.x, y_mid, center.z + hz - ht),
            QuatFx::IDENTITY,
            Vec3Fx::new(size.x, size.y, t),
            PrimitiveKind::Box,
        )?;
        let w = self.spawn_prim(
            "wall_w",
            Vec3Fx::new(center.x - hx + ht, y_mid, center.z),
            QuatFx::IDENTITY,
            Vec3Fx::new(t, size.y, size.z),
            PrimitiveKind::Box,
        )?;
        let e = self.spawn_prim(
            "wall_e",
            Vec3Fx::new(center.x + hx - ht, y_mid, center.z),
            QuatFx::IDENTITY,
            Vec3Fx::new(t, size.y, size.z),
            PrimitiveKind::Box,
        )?;
        Ok(vec![floor, n, s, w, e])
    }

    /// Builds a floor plus two parallel side walls along `Z` (`along_z = true`) or `X`.
    pub fn corridor(
        &mut self,
        center: Vec3Fx,
        length: Fx,
        width: Fx,
        wall_h: Fx,
        t: Fx,
        along_z: bool,
    ) -> Result<Vec<Node3dId>, Scene3dError> {
        let (ht, hw) = (t.div(Fx::from_int(2)), width.div(Fx::from_int(2)));
        let y_mid = center.y + wall_h.div(Fx::from_int(2));
        let (sx, sz) = if along_z {
            (width, length)
        } else {
            (length, width)
        };
        let floor = self.spawn_prim(
            "corridor_floor",
            Vec3Fx::new(center.x, center.y - ht, center.z),
            QuatFx::IDENTITY,
            Vec3Fx::new(sx, t, sz),
            PrimitiveKind::Box,
        )?;
        let (off, ws) = if along_z {
            (
                Vec3Fx::new(hw - ht, Fx::ZERO, Fx::ZERO),
                Vec3Fx::new(t, wall_h, length),
            )
        } else {
            (
                Vec3Fx::new(Fx::ZERO, Fx::ZERO, hw - ht),
                Vec3Fx::new(length, wall_h, t),
            )
        };
        let a = self.spawn_prim(
            "corridor_a",
            Vec3Fx::new(center.x, y_mid, center.z) - off,
            QuatFx::IDENTITY,
            ws,
            PrimitiveKind::Box,
        )?;
        let b = self.spawn_prim(
            "corridor_b",
            Vec3Fx::new(center.x, y_mid, center.z) + off,
            QuatFx::IDENTITY,
            ws,
            PrimitiveKind::Box,
        )?;
        Ok(vec![floor, a, b])
    }

    /// Builds `steps` ascending blocks along `step_dir`.
    pub fn stair_run(
        &mut self,
        start: Vec3Fx,
        step_dir: Vec3Fx,
        steps: u16,
        width: Fx,
        rise: Fx,
        run: Fx,
    ) -> Result<Vec<Node3dId>, Scene3dError> {
        let dir = step_dir.normalize_or_zero();
        let (sx, sz) = if dir.x.abs() > dir.z.abs() {
            (run, width)
        } else {
            (width, run)
        };
        let mut out = Vec::with_capacity(usize::from(steps));
        for i in 0..steps {
            let fi = Fx::from_int(i32::from(i));
            let h = rise * Fx::from_int(i32::from(i + 1));
            let pos =
                start + dir * (run * fi) + Vec3Fx::new(Fx::ZERO, h.div(Fx::from_int(2)), Fx::ZERO);
            out.push(self.spawn_prim(
                "step",
                pos,
                QuatFx::IDENTITY,
                Vec3Fx::new(sx, h, sz),
                PrimitiveKind::Box,
            )?);
        }
        Ok(out)
    }

    pub fn ramp(
        &mut self,
        center: Vec3Fx,
        size: Vec3Fx,
        yaw: Angle,
    ) -> Result<Node3dId, Scene3dError> {
        let rot = QuatFx::from_axis_angle(Vec3Fx::Y, yaw);
        self.spawn_prim("ramp", center, rot, size, PrimitiveKind::Ramp)
    }

    pub fn pillar_row(
        &mut self,
        start: Vec3Fx,
        step: Vec3Fx,
        count: u16,
        size: Vec3Fx,
    ) -> Result<Vec<Node3dId>, Scene3dError> {
        let mut out = Vec::with_capacity(usize::from(count));
        for i in 0..count {
            let pos = start + step * Fx::from_int(i32::from(i));
            out.push(self.spawn_prim(
                "pillar",
                pos,
                QuatFx::IDENTITY,
                size,
                PrimitiveKind::Cylinder,
            )?);
        }
        Ok(out)
    }

    /// Splits a wall around a centered rectangular doorway into two side jambs plus an upper lintel.
    #[allow(clippy::too_many_arguments)]
    pub fn doorway_wall(
        &mut self,
        center: Vec3Fx,
        width: Fx,
        height: Fx,
        t: Fx,
        door_w: Fx,
        door_h: Fx,
        along_x: bool,
    ) -> Result<Vec<Node3dId>, Scene3dError> {
        let side_w = ((width - door_w).div(Fx::from_int(2))).max(Fx::ZERO);
        let side_off = (door_w + side_w).div(Fx::from_int(2));
        let top_h = (height - door_h).max(Fx::ZERO);
        let axis = if along_x { Vec3Fx::X } else { Vec3Fx::Z };
        let dims = |w, h| {
            if along_x {
                Vec3Fx::new(w, h, t)
            } else {
                Vec3Fx::new(t, h, w)
            }
        };
        let mut out = Vec::new();
        if side_w.0 > 0 {
            out.push(self.spawn_prim(
                "jamb_a",
                center - axis * side_off,
                QuatFx::IDENTITY,
                dims(side_w, height),
                PrimitiveKind::Box,
            )?);
            out.push(self.spawn_prim(
                "jamb_b",
                center + axis * side_off,
                QuatFx::IDENTITY,
                dims(side_w, height),
                PrimitiveKind::Box,
            )?);
        }
        if top_h.0 > 0 {
            let l_y = center.y - height.div(Fx::from_int(2)) + door_h + top_h.div(Fx::from_int(2));
            out.push(self.spawn_prim(
                "lintel",
                Vec3Fx::new(center.x, l_y, center.z),
                QuatFx::IDENTITY,
                dims(door_w, top_h),
                PrimitiveKind::Box,
            )?);
        }
        Ok(out)
    }
}
