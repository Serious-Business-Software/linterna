use crate::schema::{GlbJsonRoot, GlbNode, JsonDecimal};
use crate::wire::Asset3dError;
use fixed::{Angle, Fx, QuatFx, Vec3Fx, isqrt_u128};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthoredForward {
    PosZ,
    NegZ,
    PosX,
    NegX,
}

impl AuthoredForward {
    fn parse(s: &str) -> Result<Self, Asset3dError> {
        match s {
            "+Z" | "pos_z" => Ok(Self::PosZ),
            "-Z" | "neg_z" => Ok(Self::NegZ),
            "+X" | "pos_x" => Ok(Self::PosX),
            "-X" | "neg_x" => Ok(Self::NegX),
            _ => Err(Asset3dError::InvalidForward(s.to_owned())),
        }
    }

    pub fn turn_quat(self) -> QuatFx {
        match self {
            Self::NegZ => QuatFx::IDENTITY,
            Self::PosZ => QuatFx::from_q30_normalized(0, QuatFx::ONE_Q30, 0, 0),
            Self::PosX => QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN),
            Self::NegX => QuatFx::from_axis_angle(Vec3Fx::Y, Angle::QUARTER_TURN.neg()),
        }
    }

    pub fn rotate_vec3(self, v: Vec3Fx) -> Vec3Fx {
        match self {
            Self::NegZ => v,
            Self::PosZ => Vec3Fx::new(v.x.neg(), v.y, v.z.neg()),
            Self::PosX => Vec3Fx::new(v.z, v.y, v.x.neg()),
            Self::NegX => Vec3Fx::new(v.z.neg(), v.y, v.x),
        }
    }

    pub fn turn_f32_words(self, [x, y, z]: [u32; 3]) -> [u32; 3] {
        let flip = |w: u32| {
            if (w & 0x7FFF_FFFF) == 0 {
                0
            } else {
                w ^ 0x8000_0000
            }
        };
        match self {
            Self::NegZ => [x, y, z],
            Self::PosZ => [flip(x), y, flip(z)],
            Self::PosX => [z, y, flip(x)],
            Self::NegX => [flip(z), y, x],
        }
    }
}

pub fn resolve_forward(root: &GlbJsonRoot) -> Result<AuthoredForward, Asset3dError> {
    let a = root
        .asset
        .extras
        .as_ref()
        .and_then(|e| e.render_forward.as_deref());
    let sc = root.scene.unwrap_or(0) as usize;
    let s = root
        .scenes
        .get(sc)
        .and_then(|x| x.extras.as_ref())
        .and_then(|e| e.render_forward.as_deref());
    match (
        a.map(AuthoredForward::parse).transpose()?,
        s.map(AuthoredForward::parse).transpose()?,
    ) {
        (Some(x), Some(y)) if x != y => Err(Asset3dError::ConflictingForward),
        (Some(x), _) | (None, Some(x)) => Ok(x),
        (None, None) => Ok(AuthoredForward::PosZ),
    }
}

pub fn decompose_node_matrix(
    m: &[JsonDecimal; 16],
) -> Result<(Vec3Fx, QuatFx, Vec3Fx), Asset3dError> {
    let t = Vec3Fx::new(m[12].to_fx()?, m[13].to_fx()?, m[14].to_fx()?);
    let col = |i: usize| -> Result<[i64; 3], Asset3dError> {
        Ok([
            m[i].to_scaled(1 << 30)?,
            m[i + 1].to_scaled(1 << 30)?,
            m[i + 2].to_scaled(1 << 30)?,
        ])
    };
    let (c0, c1, c2) = (col(0)?, col(4)?, col(8)?);
    let len = |c: [i64; 3]| {
        isqrt_u128(
            c.into_iter()
                .map(|v| (v as i128).unsigned_abs().pow(2))
                .sum(),
        )
    };
    let (ux, uy, uz) = (len(c0), len(c1), len(c2));
    if ux == 0 || uy == 0 || uz == 0 {
        return Ok((t, QuatFx::IDENTITY, Vec3Fx::ZERO));
    }
    let norm = |c: [i64; 3], s: u64| c.map(|v| (((v as i128) << 30) / i128::from(s)) as i32);
    let (mut u0, u1, u2) = (norm(c0, ux), norm(c1, uy), norm(c2, uz));
    let cross = [
        i128::from(u1[1]) * i128::from(u2[2]) - i128::from(u1[2]) * i128::from(u2[1]),
        i128::from(u1[2]) * i128::from(u2[0]) - i128::from(u1[0]) * i128::from(u2[2]),
        i128::from(u1[0]) * i128::from(u2[1]) - i128::from(u1[1]) * i128::from(u2[0]),
    ];
    let det =
        i128::from(u0[0]) * cross[0] + i128::from(u0[1]) * cross[1] + i128::from(u0[2]) * cross[2];
    let neg_x = det < 0;
    if neg_x {
        u0 = [-u0[0], -u0[1], -u0[2]];
    }
    let ([r00, r10, r20], [r01, r11, r21], [r02, r12, r22]) =
        (u0.map(i128::from), u1.map(i128::from), u2.map(i128::from));
    let one = i128::from(QuatFx::ONE_Q30);
    let tr = r00 + r11 + r22;
    let (qx, qy, qz, qw) = if tr > 0 {
        (r21 - r12, r02 - r20, r10 - r01, one + tr)
    } else if r00 >= r11 && r00 >= r22 {
        (one + r00 - r11 - r22, r01 + r10, r02 + r20, r21 - r12)
    } else if r11 >= r22 {
        (r01 + r10, one + r11 - r00 - r22, r12 + r21, r02 - r20)
    } else {
        (r02 + r20, r12 + r21, one + r22 - r00 - r11, r10 - r01)
    };
    let rot = QuatFx::from_q30_normalized(
        (qx >> 2) as i32,
        (qy >> 2) as i32,
        (qz >> 2) as i32,
        (qw >> 2) as i32,
    );
    let to_fx = |v: u64, neg: bool| -> Result<Fx, Asset3dError> {
        let q16 = ((u128::from(v) + (1 << 13)) >> 14) as i128;
        i32::try_from(if neg { -q16 } else { q16 })
            .map(Fx)
            .map_err(|_| Asset3dError::InvalidAccessor("matrix scale out of Fx range"))
    };
    Ok((
        t,
        rot,
        Vec3Fx::new(to_fx(ux, neg_x)?, to_fx(uy, false)?, to_fx(uz, false)?),
    ))
}

pub fn node_local_trs(node: &GlbNode) -> Result<(Vec3Fx, QuatFx, Vec3Fx), Asset3dError> {
    if let Some(m) = &node.matrix {
        return decompose_node_matrix(m);
    }
    let t = match &node.translation {
        Some(v) => Vec3Fx::new(v[0].to_fx()?, v[1].to_fx()?, v[2].to_fx()?),
        None => Vec3Fx::ZERO,
    };
    let r = match &node.rotation {
        Some(q) => QuatFx::from_q30_normalized(
            q[0].to_q30()?,
            q[1].to_q30()?,
            q[2].to_q30()?,
            q[3].to_q30()?,
        ),
        None => QuatFx::IDENTITY,
    };
    let s = match &node.scale {
        Some(v) => Vec3Fx::new(v[0].to_fx()?, v[1].to_fx()?, v[2].to_fx()?),
        None => Vec3Fx::ONE,
    };
    Ok((t, r, s))
}
