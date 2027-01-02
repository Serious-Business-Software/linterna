//! `.scene3d.json` schema, exact `Fx::from_decimal` parsing, and RFC 6901 pointer overrides.

use crate::Scene3dError;
use fixed::Fx;
use schemars::JsonSchema;
use serde::de::{Error as DeError, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

/// Exact fixed-point scalar serialized as a terminating decimal string and parsed via `Fx::from_decimal`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, JsonSchema)]
#[schemars(with = "String")]
pub struct DecimalFx(pub Fx);

impl Serialize for DecimalFx {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let raw = self.0.raw();
        if raw == 0 {
            return s.serialize_str("0");
        }
        let mut out = if raw < 0 {
            "-".to_string()
        } else {
            String::new()
        };
        let u = u64::from(raw.unsigned_abs());
        out.push_str(&(u >> 16).to_string());
        let mut rem = u & 0xFFFF;
        if rem != 0 {
            out.push('.');
            while rem != 0 {
                rem *= 10;
                out.push(char::from(b'0' + (rem >> 16) as u8));
                rem &= 0xFFFF;
            }
        }
        s.serialize_str(&out)
    }
}

struct DecimalVisitor;

impl<'de> Visitor<'de> for DecimalVisitor {
    type Value = DecimalFx;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a decimal string or integer fitting in fixed-point Fx")
    }
    fn visit_str<E: DeError>(self, v: &str) -> Result<DecimalFx, E> {
        Fx::from_decimal(v).map(DecimalFx).map_err(E::custom)
    }
    fn visit_i64<E: DeError>(self, v: i64) -> Result<DecimalFx, E> {
        self.visit_str(&v.to_string())
    }
    fn visit_u64<E: DeError>(self, v: u64) -> Result<DecimalFx, E> {
        self.visit_str(&v.to_string())
    }
}

impl<'de> Deserialize<'de> for DecimalFx {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<DecimalFx, D::Error> {
        d.deserialize_any(DecimalVisitor)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PrimitiveKind {
    Box,
    Sphere,
    Capsule,
    Cylinder,
    Cone,
    Ramp,
    Plane,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum LightKindDoc {
    Directional,
    Point {
        range: DecimalFx,
    },
    Spot {
        range: DecimalFx,
        angle_deg: DecimalFx,
    },
}

/// A local-space ball, or a capsule when a second endpoint is supplied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BlobPartDoc {
    pub from: [DecimalFx; 3],
    #[serde(default)]
    pub to: Option<[DecimalFx; 3]>,
    pub radius: DecimalFx,
}

fn default_blob_cells() -> u8 {
    32
}

fn default_blob_shadows() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum NodePayload {
    Primitive {
        shape: PrimitiveKind,
        #[serde(default)]
        size: Option<[DecimalFx; 3]>,
    },
    Billboard {
        sprite: String,
        #[serde(default)]
        size: Option<[DecimalFx; 2]>,
    },
    Model {
        id: String,
    },
    SplatCloud {
        id: String,
        #[serde(default)]
        tint: Option<[u8; 4]>,
        #[serde(default)]
        cast_shadows: bool,
    },
    /// A blob with one material and up to 32 local-space balls and capsules.
    Blob {
        #[serde(default)]
        blend: DecimalFx,
        #[schemars(length(min = 1, max = 32))]
        parts: Vec<BlobPartDoc>,
        #[serde(default = "default_blob_cells")]
        #[schemars(range(min = 4, max = 48))]
        cells: u8,
        #[serde(default = "default_blob_shadows")]
        cast_shadows: bool,
    },
    Light {
        light: LightKindDoc,
        color: [u8; 4],
        intensity: DecimalFx,
        #[serde(default)]
        shadows: bool,
    },
    CameraBookmark {
        #[serde(default)]
        fov_deg: Option<DecimalFx>,
    },
    Landmark,
    PrefabRef {
        path: String,
        #[serde(default)]
        overrides: BTreeMap<String, Value>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ColliderKindDoc {
    Static,
    Dynamic,
    Trigger,
    #[default]
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MaterialDoc {
    pub base_color: [u8; 4],
    #[serde(default)]
    pub metallic: u8,
    #[serde(default = "default_roughness")]
    pub roughness: u8,
    #[serde(default)]
    pub shading: Option<String>,
    #[serde(default)]
    pub double_sided: bool,
}

fn default_roughness() -> u8 {
    180
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SceneNodeDoc {
    pub parent: Option<String>,
    pub pos: [DecimalFx; 3],
    pub rot_deg: Option<[DecimalFx; 3]>,
    pub quat_q30: Option<[i32; 4]>,
    pub scale: [DecimalFx; 3],
    pub payload: Option<NodePayload>,
    pub material: Option<MaterialDoc>,
    pub collider: Option<ColliderKindDoc>,
}

impl Default for SceneNodeDoc {
    fn default() -> Self {
        Self {
            parent: None,
            pos: [DecimalFx(Fx::ZERO); 3],
            rot_deg: None,
            quat_q30: None,
            scale: [DecimalFx(Fx::ONE); 3],
            payload: None,
            material: None,
            collider: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeMeta {
    pub payload: Option<NodePayload>,
    pub material: Option<MaterialDoc>,
    pub collider: Option<ColliderKindDoc>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scene3dDoc {
    #[serde(default)]
    pub origin: Option<[DecimalFx; 3]>,
    #[serde(deserialize_with = "deserialize_nodes")]
    pub nodes: BTreeMap<String, SceneNodeDoc>,
}

fn deserialize_nodes<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, SceneNodeDoc>, D::Error> {
    struct NodesVisitor;
    impl<'de> Visitor<'de> for NodesVisitor {
        type Value = BTreeMap<String, SceneNodeDoc>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a map of unique non-empty node names without '/' or '~'")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut acc: M) -> Result<Self::Value, M::Error> {
            let mut out = BTreeMap::new();
            while let Some((k, v)) = acc.next_entry::<String, SceneNodeDoc>()? {
                if k.is_empty() || k.contains('/') || k.contains('~') {
                    return Err(M::Error::custom(format!("invalid node name {k:?}")));
                }
                if out.contains_key(&k) {
                    return Err(M::Error::custom(format!("duplicate node {k:?}")));
                }
                out.insert(k, v);
            }
            Ok(out)
        }
    }
    d.deserialize_map(NodesVisitor)
}

fn ferr(e: impl fmt::Display) -> Scene3dError {
    Scene3dError::Format(e.to_string())
}

impl Scene3dDoc {
    pub fn from_json_str(s: &str) -> Result<Scene3dDoc, Scene3dError> {
        serde_json::from_str(s).map_err(ferr)
    }

    pub fn apply_overrides(
        &mut self,
        overrides: &BTreeMap<String, Value>,
    ) -> Result<(), Scene3dError> {
        if overrides.is_empty() {
            return Ok(());
        }
        let mut root = serde_json::to_value(&*self).map_err(ferr)?;
        for (ptr, val) in overrides {
            *root
                .pointer_mut(ptr)
                .ok_or_else(|| ferr(format!("missing JSON pointer {ptr:?}")))? = val.clone();
        }
        *self = serde_json::from_value(root).map_err(ferr)?;
        Ok(())
    }
}
