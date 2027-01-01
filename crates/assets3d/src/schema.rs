use crate::wire::Asset3dError;
use fixed::{Fx, ParseFxError, decimal_scaled};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;
use std::collections::BTreeMap;

#[derive(Debug, Serialize)]
pub struct JsonDecimal(pub Box<RawValue>);

impl Clone for JsonDecimal {
    fn clone(&self) -> Self {
        Self(RawValue::from_string(self.0.get().to_owned()).expect("valid json decimal"))
    }
}
impl PartialEq for JsonDecimal {
    fn eq(&self, other: &Self) -> bool {
        self.0.get() == other.0.get()
    }
}
impl Eq for JsonDecimal {}
impl<'de> Deserialize<'de> for JsonDecimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Box::<RawValue>::deserialize(deserializer)?;
        if !raw
            .get()
            .starts_with(|c: char| c == '-' || c.is_ascii_digit())
        {
            return Err(serde::de::Error::custom("expected JSON number"));
        }
        Ok(Self(raw))
    }
}
impl JsonDecimal {
    pub fn as_str(&self) -> &str {
        self.0.get()
    }
    fn map_err(&self, e: ParseFxError) -> Asset3dError {
        let s = self.0.get().to_owned();
        match e {
            ParseFxError::OutOfRange => Asset3dError::DecimalOutOfRange(s),
            _ => Asset3dError::InvalidDecimal(s),
        }
    }
    pub fn to_fx(&self) -> Result<Fx, Asset3dError> {
        Fx::from_decimal(self.0.get()).map_err(|e| self.map_err(e))
    }
    pub fn to_q30(&self) -> Result<i32, Asset3dError> {
        let v = decimal_scaled(self.0.get(), 1 << 30).map_err(|e| self.map_err(e))?;
        i32::try_from(v).map_err(|_| Asset3dError::DecimalOutOfRange(self.0.get().to_owned()))
    }
    pub fn to_scaled(&self, scale: i64) -> Result<i64, Asset3dError> {
        decimal_scaled(self.0.get(), scale).map_err(|e| self.map_err(e))
    }
}

fn default_mode() -> u32 {
    4
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbJsonRoot {
    pub asset: GlbAsset,
    pub scene: Option<u32>,
    pub scenes: Vec<GlbScene>,
    pub nodes: Vec<GlbNode>,
    pub meshes: Vec<GlbMesh>,
    pub materials: Vec<GlbMaterial>,
    pub textures: Vec<GlbTexture>,
    pub images: Vec<GlbImage>,
    pub buffer_views: Vec<GlbBufferView>,
    pub accessors: Vec<GlbAccessor>,
    pub skins: Vec<GlbSkin>,
    pub animations: Vec<GlbAnimation>,
    pub extensions_used: Vec<String>,
    pub extensions_required: Vec<String>,
    pub extensions: Option<GlbRootExtensions>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbAsset {
    pub version: String,
    pub extras: Option<GlbForwardExtras>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbForwardExtras {
    pub render_forward: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbScene {
    pub nodes: Vec<u32>,
    pub extras: Option<GlbForwardExtras>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbNode {
    pub name: Option<String>,
    pub children: Vec<u32>,
    pub mesh: Option<u32>,
    pub skin: Option<u32>,
    pub translation: Option<[JsonDecimal; 3]>,
    pub rotation: Option<[JsonDecimal; 4]>,
    pub scale: Option<[JsonDecimal; 3]>,
    pub matrix: Option<[JsonDecimal; 16]>,
    pub weights: Vec<JsonDecimal>,
    pub extras: Option<GlbNodeExtras>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbNodeExtras {
    pub render_landmark: Option<String>,
    pub render_equipment: Option<GlbEquipmentExtras>,
    pub linterna: Option<GlbLinternaExtras>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbEquipmentExtras {
    pub id: String,
    pub parts: Vec<String>,
}

/// A word is the shape that physics makes of a mesh. An object or a list is what keeps springs out of a joint.
#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum GlbCollider {
    Shape(String),
    Springs(Box<RawValue>),
}

impl<'de> Deserialize<'de> for GlbCollider {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = Box::<RawValue>::deserialize(d)?;
        match raw.get().as_bytes().first() {
            Some(b'{' | b'[') => Ok(Self::Springs(raw)),
            _ => serde_json::from_str(raw.get())
                .map(Self::Shape)
                .map_err(serde::de::Error::custom),
        }
    }
}

impl GlbLinternaExtras {
    /// The word that says what physics makes of the node's mesh.
    pub(crate) fn shape(&self) -> Option<&str> {
        match &self.collider {
            Some(GlbCollider::Shape(shape)) => Some(shape),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbLinternaExtras {
    pub collider: Option<GlbCollider>,
    /// How far the joint bends and how it swings, which only [`crate::BodyRules3d::from_glb`] looks into.
    pub limit: Option<Box<RawValue>>,
    pub spring: Option<Box<RawValue>>,
    /// Its place in a sheet of cloth, which only [`crate::ClothRules3d::from_glb`] looks into.
    pub cloth: Option<Box<RawValue>>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbMesh {
    pub name: Option<String>,
    pub primitives: Vec<GlbPrimitive>,
    pub weights: Vec<JsonDecimal>,
    pub extras: Option<GlbMeshExtras>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbMeshExtras {
    pub target_names: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlbPrimitive {
    #[serde(default)]
    pub attributes: BTreeMap<String, u32>,
    pub indices: Option<u32>,
    pub material: Option<u32>,
    #[serde(default = "default_mode")]
    pub mode: u32,
    #[serde(default)]
    pub targets: Vec<BTreeMap<String, u32>>,
    pub extras: Option<GlbPrimitiveExtras>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbPrimitiveExtras {
    pub render_part_name: Option<String>,
    pub render_part_order: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbBufferView {
    pub buffer: u32,
    pub byte_offset: u32,
    pub byte_length: u32,
    pub byte_stride: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbAccessor {
    pub buffer_view: Option<u32>,
    pub byte_offset: u32,
    pub component_type: u32,
    pub normalized: bool,
    pub count: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub sparse: Option<GlbAccessorSparse>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbAccessorSparse {
    pub count: u32,
    pub indices: GlbSparseIndices,
    pub values: GlbSparseValues,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbSparseIndices {
    pub buffer_view: u32,
    pub byte_offset: u32,
    pub component_type: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbSparseValues {
    pub buffer_view: u32,
    pub byte_offset: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbMaterial {
    pub name: Option<String>,
    pub pbr_metallic_roughness: Option<GlbPbrMetallicRoughness>,
    pub normal_texture: Option<GlbTextureInfo>,
    pub occlusion_texture: Option<GlbTextureInfo>,
    pub emissive_texture: Option<GlbTextureInfo>,
    pub emissive_factor: Option<[JsonDecimal; 3]>,
    pub alpha_mode: Option<String>,
    pub alpha_cutoff: Option<JsonDecimal>,
    pub double_sided: bool,
    pub extensions: Option<GlbMaterialExtensions>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbPbrMetallicRoughness {
    pub base_color_factor: Option<[JsonDecimal; 4]>,
    pub base_color_texture: Option<GlbTextureInfo>,
    pub metallic_factor: Option<JsonDecimal>,
    pub roughness_factor: Option<JsonDecimal>,
    pub metallic_roughness_texture: Option<GlbTextureInfo>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbTextureInfo {
    pub index: u32,
    pub tex_coord: u32,
    pub scale: Option<JsonDecimal>,
    pub strength: Option<JsonDecimal>,
    pub extensions: Option<GlbTextureExtensions>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbTexture {
    pub sampler: Option<u32>,
    pub source: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbImage {
    pub buffer_view: Option<u32>,
    pub mime_type: Option<String>,
    pub uri: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbMaterialExtensions {
    #[serde(rename = "KHR_materials_emissive_strength")]
    pub emissive_strength: Option<GlbEmissiveStrengthExt>,
    #[serde(rename = "KHR_materials_unlit")]
    pub unlit: Option<serde_json::Value>,
    #[serde(rename = "KHR_materials_diffuse_transmission")]
    pub diffuse_transmission: Option<GlbDiffuseTransmissionExt>,
    #[serde(rename = "KHR_materials_volume")]
    pub volume: Option<GlbVolumeExt>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbDiffuseTransmissionExt {
    #[serde(rename = "diffuseTransmissionFactor")]
    pub factor: Option<JsonDecimal>,
    #[serde(rename = "diffuseTransmissionTexture")]
    pub texture: Option<serde_json::Value>,
    #[serde(rename = "diffuseTransmissionColorFactor")]
    pub color_factor: Option<[JsonDecimal; 3]>,
    #[serde(rename = "diffuseTransmissionColorTexture")]
    pub color_texture: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbVolumeExt {
    pub thickness_factor: Option<JsonDecimal>,
    pub thickness_texture: Option<serde_json::Value>,
    pub attenuation_distance: Option<JsonDecimal>,
    pub attenuation_color: Option<[JsonDecimal; 3]>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbEmissiveStrengthExt {
    pub emissive_strength: Option<JsonDecimal>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbTextureExtensions {
    #[serde(rename = "KHR_texture_transform")]
    pub texture_transform: Option<GlbTextureTransformExt>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbTextureTransformExt {
    pub offset: Option<[JsonDecimal; 2]>,
    pub rotation: Option<JsonDecimal>,
    pub scale: Option<[JsonDecimal; 2]>,
    pub tex_coord: Option<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbRootExtensions {
    #[serde(rename = "KHR_lights_punctual")]
    pub lights_punctual: Option<GlbLightsPunctualRootExt>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbLightsPunctualRootExt {
    pub lights: Vec<GlbPunctualLightExt>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbPunctualLightExt {
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub color: Option<[JsonDecimal; 3]>,
    pub intensity: Option<JsonDecimal>,
    pub range: Option<JsonDecimal>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbSkin {
    pub name: Option<String>,
    pub inverse_bind_matrices: Option<u32>,
    pub skeleton: Option<u32>,
    pub joints: Vec<u32>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlbAnimation {
    pub name: Option<String>,
    pub channels: Vec<GlbAnimChannel>,
    pub samplers: Vec<GlbAnimSampler>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbAnimChannel {
    pub sampler: u32,
    pub target: GlbAnimTarget,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbAnimTarget {
    pub node: Option<u32>,
    pub path: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct GlbAnimSampler {
    pub input: u32,
    pub interpolation: Option<String>,
    pub output: u32,
}
