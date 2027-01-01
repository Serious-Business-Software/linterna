#![forbid(unsafe_code)]

pub mod accessor;
pub mod animation;
pub mod body_rules;
pub mod clip;
mod cloth_extras;
pub mod cloth_rules;
mod cloth_sheets;
pub mod clusters;
pub mod extract;
pub mod forward;
mod joint_extras;
pub mod joint_rules;
pub mod l3d;
pub mod l3d2;
mod l3d2_decode;
pub mod l3d2_meta;
pub mod l3d2_morph;
pub mod l3d2_rows;
pub mod l3d2_sim;
pub mod l3d2_types;
pub mod l3d_dec;
pub mod material;
pub mod model;
pub mod morph;
pub mod pages;
mod pieces;
pub mod schema;
pub mod splat_extras;
pub mod splats;
pub mod subsurface;
pub mod tex_decode;
pub mod validate;
pub mod verts;
pub mod wire;

pub use accessor::ParsedGlb;
pub use animation::{
    JointAsset3d, MAX_SKIN_JOINTS, RawClipAsset3d, RawEvent3d, RawInterp3d, RawTangentData3d,
    RawTangents3d, RawTrack3d, RawTrackKind3d, SkinBindAsset3d, extract_skins,
};
pub use body_rules::{BodyRules3d, ColliderRule3d, FeelRule3d, RulesView3d};
pub use clip::{extract_skins_and_clips, extract_skins_and_clips_with_diagnostics};
pub use cloth_rules::{CLOTH_TAG, ClothFeelRule3d, ClothRowRule3d, ClothRules3d, ClothSheetRule3d};
pub use clusters::{CLUSTER_TAG, Cluster3d, ClusterGroup3d, ClusteredPart3d};
pub use extract::{
    ColliderTag3d, EquipmentSet3d, ExtractedCollider3d, ModelSimData, Socket3d, extract_model_sim,
};
pub use forward::{AuthoredForward, decompose_node_matrix, node_local_trs, resolve_forward};
pub use joint_rules::{
    JOINT_RULES_TAG, JointRules3d, LimitKind3d, LimitRule3d, RuleFrom3d, SpringRule3d,
};
pub use l3d2::{L3dView, crc32_ieee, write_l3d2_container};
pub use l3d2_meta::*;
pub use l3d2_morph::*;
pub use l3d2_rows::encode_texture_rows;
pub use l3d2_sim::{L3dSimBundle, decode_sim0, encode_sim0, pack_quat_s3, unpack_quat_s3};
pub use l3d2_types::*;
pub use material::{
    DecodedTexture3d, ImportDiagnostics, MaterialAsset3d, PunctualLightAsset3d, UvTransform3d,
    extract_materials, extract_materials_and_diagnostics, extract_textures_and_diagnostics,
};
pub use model::ModelAsset3d;
pub use morph::{MAX_MORPH_TARGETS, MeshMorphTargets3d, MorphTargetAsset3d, extract_morph_targets};
pub use pages::{
    PAGE_INDICES, PAGE_LIST_TAG, PAGE_VERTEX_BYTES, PAGES_TAG, Page3d, PageMesh3d, Paged3d,
    PagedCluster3d, PagedPart3d,
};
pub use schema::*;
pub use splat_extras::*;
pub use splats::*;
pub use subsurface::{SUBSURFACE_EXTENSIONS, SUBSURFACE_TAG, Subsurface3d};
pub use validate::parse_and_validate_glb;
pub use verts::{L3D_MAGIC, L3dVertexWords, SubmeshAsset3d, build_submesh_vertices};
pub use wire::{
    Asset3dError, CHUNK_BIN, CHUNK_JSON, GLB_MAGIC, GLB_VERSION, RawGlbChunks, parse_glb_chunks,
};
