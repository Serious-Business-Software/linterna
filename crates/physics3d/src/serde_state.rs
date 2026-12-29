use crate::types::{Collider3dId, ColliderShape3d, Joint3dId};
use crate::world::{JointRecord, Manifold3};
use field3d::Field3;
use fixed::{Aabb3, Angle, Fx, Vec3Fx};
use geom3d::{Convex3, HeightField3, TriMesh3};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use std::collections::BTreeMap;

fn v_arr(v: Vec3Fx) -> [i32; 3] {
    [v.x.0, v.y.0, v.z.0]
}

fn arr_v(a: [i32; 3]) -> Vec3Fx {
    Vec3Fx::new(Fx(a[0]), Fx(a[1]), Fx(a[2]))
}

pub(crate) mod shape_serde {
    use super::*;

    #[derive(Serialize, Deserialize)]
    enum ConvexDto {
        Sphere(i32),
        Box3([i32; 3]),
        CapsuleY(i32, i32),
        Hull(Vec<[i32; 3]>),
    }

    #[derive(Serialize, Deserialize)]
    enum ShapeDto {
        Convex(ConvexDto),
        TriMesh {
            verts: Vec<[i32; 3]>,
            tris: Vec<[u32; 3]>,
        },
        HeightField {
            cols: usize,
            rows: usize,
            cell: i32,
            heights: Vec<i32>,
        },
        HeightFieldPositiveZ {
            cols: usize,
            rows: usize,
            cell: i32,
            heights: Vec<i32>,
        },
        Field(Field3),
    }

    pub fn serialize<S: Serializer>(s: &ColliderShape3d, ser: S) -> Result<S::Ok, S::Error> {
        let dto = match s {
            ColliderShape3d::Convex(Convex3::Sphere { radius }) => {
                ShapeDto::Convex(ConvexDto::Sphere(radius.0))
            }
            ColliderShape3d::Convex(Convex3::Box3 { half_extents }) => {
                ShapeDto::Convex(ConvexDto::Box3(v_arr(*half_extents)))
            }
            ColliderShape3d::Convex(Convex3::CapsuleY {
                half_height,
                radius,
            }) => ShapeDto::Convex(ConvexDto::CapsuleY(half_height.0, radius.0)),
            ColliderShape3d::Convex(Convex3::Hull { points }) => {
                ShapeDto::Convex(ConvexDto::Hull(points.iter().copied().map(v_arr).collect()))
            }
            ColliderShape3d::TriMesh(m) => ShapeDto::TriMesh {
                verts: m.vertices().iter().copied().map(v_arr).collect(),
                tris: m.triangles().to_vec(),
            },
            ColliderShape3d::HeightField(h) if h.is_positive_z() => {
                ShapeDto::HeightFieldPositiveZ {
                    cols: h.cols(),
                    rows: h.rows(),
                    cell: h.cell_size().0,
                    heights: h.heights().iter().map(|v| v.0).collect(),
                }
            }
            ColliderShape3d::HeightField(h) => ShapeDto::HeightField {
                cols: h.cols(),
                rows: h.rows(),
                cell: h.cell_size().0,
                heights: h.heights().iter().map(|v| v.0).collect(),
            },
            ColliderShape3d::Field(f) => ShapeDto::Field(f.clone()),
        };
        dto.serialize(ser)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<ColliderShape3d, D::Error> {
        Ok(match ShapeDto::deserialize(de)? {
            ShapeDto::Convex(ConvexDto::Sphere(r)) => {
                ColliderShape3d::Convex(Convex3::Sphere { radius: Fx(r) })
            }
            ShapeDto::Convex(ConvexDto::Box3(h)) => ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: arr_v(h),
            }),
            ShapeDto::Convex(ConvexDto::CapsuleY(hh, r)) => {
                ColliderShape3d::Convex(Convex3::CapsuleY {
                    half_height: Fx(hh),
                    radius: Fx(r),
                })
            }
            ShapeDto::Convex(ConvexDto::Hull(pts)) => ColliderShape3d::Convex(Convex3::Hull {
                points: pts.into_iter().map(arr_v).collect(),
            }),
            ShapeDto::TriMesh { verts, tris } => ColliderShape3d::TriMesh(
                TriMesh3::build(verts.into_iter().map(arr_v).collect(), tris)
                    .map_err(D::Error::custom)?,
            ),
            ShapeDto::HeightField {
                cols,
                rows,
                cell,
                heights,
            } => ColliderShape3d::HeightField(
                HeightField3::new(cols, rows, Fx(cell), heights.into_iter().map(Fx).collect())
                    .map_err(D::Error::custom)?,
            ),
            ShapeDto::HeightFieldPositiveZ {
                cols,
                rows,
                cell,
                heights,
            } => ColliderShape3d::HeightField(
                HeightField3::new_positive_z(
                    cols,
                    rows,
                    Fx(cell),
                    heights.into_iter().map(Fx).collect(),
                )
                .map_err(D::Error::custom)?,
            ),
            ShapeDto::Field(f) => ColliderShape3d::Field(f),
        })
    }
}

pub(crate) mod aabb_serde {
    use super::*;

    pub fn serialize<S: Serializer>(a: &Aabb3, s: S) -> Result<S::Ok, S::Error> {
        [v_arr(a.min), v_arr(a.max)].serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Aabb3, D::Error> {
        let [min, max] = <[[i32; 3]; 2]>::deserialize(d)?;
        Ok(Aabb3 {
            min: arr_v(min),
            max: arr_v(max),
        })
    }
}

pub(crate) mod fx2_serde {
    use super::*;

    pub fn serialize<S: Serializer>(v: &[Fx; 2], s: S) -> Result<S::Ok, S::Error> {
        [v[0].0, v[1].0].serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Fx; 2], D::Error> {
        Ok(<[i32; 2]>::deserialize(d)?.map(Fx))
    }
}

pub(crate) mod manifolds_serde {
    use super::*;

    pub fn serialize<S: Serializer>(
        m: &BTreeMap<(Collider3dId, Collider3dId), Manifold3>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        m.values().collect::<Vec<_>>().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<BTreeMap<(Collider3dId, Collider3dId), Manifold3>, D::Error> {
        Ok(Vec::<Manifold3>::deserialize(d)?
            .into_iter()
            .map(|m| ((m.a, m.b), m))
            .collect())
    }
}

pub(crate) mod more_sets_serde {
    use super::*;
    use crate::field_sets::MoreSets;

    pub fn serialize<S: Serializer>(m: &MoreSets, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(m.iter().map(|((_, _, set), m)| (set, m)))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<MoreSets, D::Error> {
        let sets = Vec::<(u8, Manifold3)>::deserialize(d)?;
        Ok(sets
            .into_iter()
            .map(|(set, m)| ((m.a, m.b, set), m))
            .collect())
    }
}

pub(crate) mod opt_angle2_serde {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Option<[Angle; 2]>, s: S) -> Result<S::Ok, S::Error> {
        v.map(|[a, b]| [a.bits(), b.bits()]).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[Angle; 2]>, D::Error> {
        Ok(Option::<[u32; 2]>::deserialize(d)?.map(|[a, b]| [Angle(a), Angle(b)]))
    }
}

pub(crate) mod opt_fx2_serde {
    use super::*;

    pub fn serialize<S: Serializer>(v: &Option<[Fx; 2]>, s: S) -> Result<S::Ok, S::Error> {
        v.map(|[a, b]| [a.0, b.0]).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[Fx; 2]>, D::Error> {
        Ok(Option::<[i32; 2]>::deserialize(d)?.map(|[a, b]| [Fx(a), Fx(b)]))
    }
}

pub(crate) mod joints_serde {
    use super::*;

    pub fn serialize<S: Serializer>(
        m: &BTreeMap<Joint3dId, JointRecord>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        m.iter()
            .map(|(&k, v)| (k, *v))
            .collect::<Vec<_>>()
            .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<BTreeMap<Joint3dId, JointRecord>, D::Error> {
        Ok(Vec::<(Joint3dId, JointRecord)>::deserialize(d)?
            .into_iter()
            .collect())
    }
}
