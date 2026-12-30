//! Meshes that a game makes while it runs, such as dug ground, a rope or a hull:
//! [`DrawItem3d::GeneratedMesh`](crate::d3::DrawItem3d::GeneratedMesh) draws them like packed models.

use crate::prelude::*;
use crate::{HashState, Rgba, StateHasher};
use alloc::sync::Arc;
use core::marker::PhantomData;
use fixed::{Fx, QuatFx, StateHash, Vec2Fx, Vec3Fx, WorldPos3};
use serde::de::{Error as _, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The plain numbers of a mesh. [`GeneratedMesh3d::new`] checks them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MeshData3d {
    pub positions: Vec<Vec3Fx>,
    /// The way the surface faces at each position, of any length but zero. Leave it empty for smooth ones made from the
    /// triangles; for hard edges, give each face positions of its own.
    pub normals: Vec<Vec3Fx>,
    /// One colour for each position, multiplied by the colour of the material. Empty is white.
    pub colors: Vec<Rgba>,
    /// Where each position is in the textures, from 0 to 1 across and down. Leave it empty without textures.
    pub uvs: Vec<Vec2Fx>,
    /// Three positions for each triangle, counted from 0, counter-clockwise seen from the front.
    pub indices: Vec<u32>,
}

/// Why [`GeneratedMesh3d::new`] refused a mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MeshError3d {
    #[error("{count} {what}, and a mesh has at most {most}: split it into several meshes")]
    TooMany {
        what: &'static str,
        count: usize,
        most: usize,
    },
    #[error("{count} {what} for {positions} positions: give one for each position, or none")]
    WrongLength {
        what: &'static str,
        count: usize,
        positions: usize,
    },
    #[error("{count} indices: a triangle takes three, so their number has to divide by 3")]
    NotTriangles { count: usize },
    #[error("index {at} is {index}, but there are {positions} positions, counted from 0")]
    NoSuchPosition {
        at: usize,
        index: u32,
        positions: usize,
    },
    #[error("normal {at} has no length")]
    ZeroNormal { at: usize },
}

struct Checked {
    data: MeshData3d,
    bounds: Option<[Vec3Fx; 2]>,
    id: StateHash,
}

/// A mesh that was checked and does not change. A clone shares its numbers, so keep it in the state and give a clone to
/// every draw item. To change what is drawn, make another mesh. Two meshes are equal when their numbers are.
///
/// Coordinates are fixed point, which has no infinities and nothing that is not a number, so those need no check.
#[derive(Clone)]
pub struct GeneratedMesh3d(Arc<Checked>);

impl GeneratedMesh3d {
    pub const MAX_VERTICES: usize = 1 << 20;
    pub const MAX_INDICES: usize = 6 << 20;

    /// Checks the numbers where they are and keeps them, without copying. A mesh without triangles draws nothing.
    pub fn new(data: MeshData3d) -> Result<GeneratedMesh3d, MeshError3d> {
        check(&data)?;
        Ok(Self::checked(data))
    }

    fn checked(data: MeshData3d) -> GeneratedMesh3d {
        let bounds = data.positions.first().map(|&first| {
            let grow = |[low, high]: [Vec3Fx; 2], p: &Vec3Fx| {
                let pick = |f: fn(Fx, Fx) -> Fx, a: Vec3Fx| {
                    Vec3Fx::new(f(a.x, p.x), f(a.y, p.y), f(a.z, p.z))
                };
                [pick(Fx::min, low), pick(Fx::max, high)]
            };
            data.positions.iter().fold([first; 2], grow)
        });
        let id = content_id(&data);
        GeneratedMesh3d(Arc::new(Checked { data, bounds, id }))
    }

    pub fn data(&self) -> &MeshData3d {
        &self.0.data
    }

    /// Two opposite corners of the upright box around all positions, or none for a mesh without any.
    pub fn bounds(&self) -> Option<[Vec3Fx; 2]> {
        self.0.bounds
    }

    /// The middle and half the size of the upright box around the mesh when it is drawn at this place, turn and scale.
    pub fn box_at(
        &self,
        pos: WorldPos3,
        rot: QuatFx,
        scale: Vec3Fx,
    ) -> Option<(WorldPos3, Vec3Fx)> {
        Some(super::splats::box_at(self.bounds()?, pos, rot, scale))
    }

    /// A number made from everything in the mesh, the same on every machine. Different meshes can share one, however
    /// unlikely, so compare meshes with `==`.
    pub fn id(&self) -> StateHash {
        self.0.id
    }
}

/// A mesh with nothing in it, which draws nothing.
impl Default for GeneratedMesh3d {
    fn default() -> Self {
        Self::checked(MeshData3d::default())
    }
}

/// How many of each there are: positions, normals, colors, uvs and indices.
fn check_counts(counts: [usize; 5]) -> Result<(), MeshError3d> {
    let [positions, normals, colors, uvs, indices] = counts;
    let limits = [
        ("positions", positions, GeneratedMesh3d::MAX_VERTICES),
        ("indices", indices, GeneratedMesh3d::MAX_INDICES),
    ];
    for (what, count, most) in limits {
        if count > most {
            return Err(MeshError3d::TooMany { what, count, most });
        }
    }
    for (what, count) in [("normals", normals), ("colors", colors), ("uvs", uvs)] {
        if count != 0 && count != positions {
            return Err(MeshError3d::WrongLength {
                what,
                count,
                positions,
            });
        }
    }
    if !indices.is_multiple_of(3) {
        return Err(MeshError3d::NotTriangles { count: indices });
    }
    Ok(())
}

fn check(data: &MeshData3d) -> Result<(), MeshError3d> {
    let positions = data.positions.len();
    check_counts([
        positions,
        data.normals.len(),
        data.colors.len(),
        data.uvs.len(),
        data.indices.len(),
    ])?;
    // At most MAX_VERTICES, so it fits.
    let outside = |&i: &u32| i >= positions as u32;
    if let Some(at) = data.indices.iter().position(outside) {
        let index = data.indices[at];
        return Err(MeshError3d::NoSuchPosition {
            at,
            index,
            positions,
        });
    }
    match data.normals.iter().position(|&n| n == Vec3Fx::ZERO) {
        Some(at) => Err(MeshError3d::ZeroNormal { at }),
        None => Ok(()),
    }
}

fn content_id(data: &MeshData3d) -> StateHash {
    let mut h = StateHasher::new();
    for list in [&data.positions, &data.normals] {
        h.write(&list.len());
        for v in list {
            h.write(&(v.x, v.y, v.z));
        }
    }
    h.write(&data.colors.len());
    data.colors.iter().for_each(|c| h.write_u32(c.packed()));
    h.write(&data.uvs);
    h.write(&data.indices);
    h.finish()
}

impl PartialEq for GeneratedMesh3d {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || (self.id() == other.id() && self.data() == other.data())
    }
}
impl Eq for GeneratedMesh3d {}

impl core::fmt::Debug for GeneratedMesh3d {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let points = self.data().positions.len();
        write!(f, "GeneratedMesh3d({points} positions)")
    }
}

/// Two words made from everything in the mesh, once when it was made, so hashing a large mesh every tick costs nothing.
impl HashState for GeneratedMesh3d {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(self.id().a);
        h.write_u32(self.id().b);
    }
}

/// Reads a list and stops at the first item beyond `MOST`, so that a damaged or hostile save cannot fill the memory.
pub(super) struct AtMost<T, const MOST: usize>(pub PhantomData<T>);

impl<'de, T: Deserialize<'de>, const MOST: usize> Visitor<'de> for AtMost<T, MOST> {
    type Value = Vec<T>;

    fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "a list of at most {MOST}")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Vec<T>, A::Error> {
        let mut list = Vec::new();
        while let Some(item) = items.next_element()? {
            if list.len() == MOST {
                let text = format_args!("a list of a mesh has at most {MOST}: split the mesh");
                return Err(A::Error::custom(text));
            }
            list.push(item);
        }
        Ok(list)
    }
}

fn at_most<'de, D: Deserializer<'de>, T: Deserialize<'de>, const MOST: usize>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    d.deserialize_seq(AtMost::<T, MOST>(PhantomData))
}

const POINTS: usize = GeneratedMesh3d::MAX_VERTICES;
const CORNERS: usize = GeneratedMesh3d::MAX_INDICES;

/// The numbers as they are saved, coordinates as raw values.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    #[serde(deserialize_with = "at_most::<_, _, POINTS>")]
    positions: Vec<[i32; 3]>,
    #[serde(deserialize_with = "at_most::<_, _, POINTS>")]
    normals: Vec<[i32; 3]>,
    #[serde(deserialize_with = "at_most::<_, _, POINTS>")]
    colors: Vec<[u8; 4]>,
    #[serde(deserialize_with = "at_most::<_, _, POINTS>")]
    uvs: Vec<[i32; 2]>,
    #[serde(deserialize_with = "at_most::<_, _, CORNERS>")]
    indices: Vec<u32>,
}

impl Serialize for GeneratedMesh3d {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let data = self.data();
        let raw = |v: &Vec3Fx| [v.x.0, v.y.0, v.z.0];
        Saved {
            positions: data.positions.iter().map(raw).collect(),
            normals: data.normals.iter().map(raw).collect(),
            colors: data.colors.iter().map(|c| [c.r, c.g, c.b, c.a]).collect(),
            uvs: data.uvs.iter().map(|v| [v.x.0, v.y.0]).collect(),
            indices: data.indices.clone(),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for GeneratedMesh3d {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let saved = Saved::deserialize(d)?;
        check_counts([
            saved.positions.len(),
            saved.normals.len(),
            saved.colors.len(),
            saved.uvs.len(),
            saved.indices.len(),
        ])
        .map_err(serde::de::Error::custom)?;
        let place = |[x, y, z]: [i32; 3]| Vec3Fx::new(Fx(x), Fx(y), Fx(z));
        let color = |[r, g, b, a]: [u8; 4]| Rgba::new(r, g, b, a);
        let uv = |[x, y]: [i32; 2]| Vec2Fx { x: Fx(x), y: Fx(y) };
        GeneratedMesh3d::new(MeshData3d {
            positions: saved.positions.into_iter().map(place).collect(),
            normals: saved.normals.into_iter().map(place).collect(),
            colors: saved.colors.into_iter().map(color).collect(),
            uvs: saved.uvs.into_iter().map(uv).collect(),
            indices: saved.indices,
        })
        .map_err(serde::de::Error::custom)
    }
}
