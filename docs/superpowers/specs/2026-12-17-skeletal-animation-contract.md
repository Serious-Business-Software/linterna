# Linterna skeletal animation contract (SK)

## Purpose and scope

Give Linterna games 2D skeletal animation that runs inside the deterministic tick: a character is a tree of bones with images and textured meshes attached to them, animated by keyframe timelines with curves, blended across layers and crossfades, bent by inverse kinematics, and able to fire frame events. Everything that can change play (bone positions, attachment points, events, hit boxes) is integer fixed-point and lives in the game's state, so replays, rollback netcode, saves and agent tools work unchanged; only the drawing is smoothed between ticks by the renderer.

The contract covers: the engine's own skeleton format (`.skel.json`) and its data model (bones, slots, skins, region, mesh, point and bounding-box attachments); textured meshes in the draw list and the renderer, which do not exist yet; keyframe timelines and curves; the animation state (tracks, queues, crossfades, replace and additive layers); one- and two-bone IK; frame events; mesh skinning and deformation; what is fixed-point and what may interpolate; importers for Spine JSON and DragonBones JSON and why those; integration with `scene`, `render`, the `linterna` facade, the agent `state` tool and `cargo xtask assets`; performance budgets; conformance tests.

Outside this contract: transform, path and physics constraints, clipping attachments, linked meshes, sequence attachments, per-slot blend modes other than normal, and slot dark colors (two-color tint) (all refused by the importers with an error naming the feature, decision 7); an in-engine skeleton editor (decision 9); runtime retargeting between different skeletons; 3D; reading Spine's binary `.skel` export or its `.atlas` files (the importer reads the JSON export and the loose images, rule 31); hot reload of skeletons while a game runs (assets are built in, as images are today).

## Current path (checked 2026-12-17 on `develop` 919245f2)

- Games draw by filling `game::DrawList` ([draw](../../../crates/game/src/draw.rs)) with `(id, snap, DrawItem)` and a `Space` per item. `DrawItem` has `Sprite`, `SpriteEx` (angle and per-axis scale, no shear), `SpriteRect`, `Polygon` (indexed solid-colour triangles, offsets from an origin, shapes and maps contract SA-18) and `Polyline`, among others. **There is no textured triangle item.** `render::mesh` ([mesh](../../../crates/render/src/mesh.rs)) turns `Polygon` and `Polyline` into `MeshVertex { pos: [f32; 2], color: u32 }` drawn by `shaders/mesh.wgsl` with no sampler.
- The renderer keeps the previous and current draw lists and interpolates by a wall-clock fraction `t` ([draw_list](../../../crates/render/src/draw_list.rs) `previous`, `place`, `place_angle`): items pair by id, variant and space, and only the anchor (`center`, `origin`, `pos`) and the angle of the turned kinds move; `Polygon` vertices are not interpolated. A `snap` item never moves between ticks. Only the frame's first atlas is drawn (`frame.rs`), and `cargo xtask assets` packs every image of a game into that atlas.
- Sprite animation today is `game::anim::Clip` (frames with tick durations; Aseprite tags become clips through `cargo xtask assets`, [GUIDE](../../GUIDE.md) "Aseprite files"). The Aseprite reader is a clean-room parser written from the public spec (`crates/devtools/src/aseprite.rs`).
- `crates/fixed`: `Fx` is Q16.16 in an `i32` with `sqrt`; `Angle` is a binary angle (a full turn is 2^32) with `sin`, `cos`, `to_vec`, `from_degrees(i32)` and `shortest_delta`; `Vec2Fx`, `WorldPos`, `Rng`, `Ease`. **There is no `atan2`, `acos` or affine matrix.** `Fx`'s `+`, `-`, `*` and `/` wrap on overflow (multiplication and division floor first). `Fx::parse` reads plain decimals without exponents. `fixed` has no serde dependency; game state stores `Fx` through `game::serde_fx`.
- `crates/scene` ([scene](../../../crates/scene/src/lib.rs)) is a node tree with decomposed transforms (`Transform { position, rotation: Angle, scale: Vec2Fx }`, `WorldTransform`, `compose`), so a non-uniformly scaled parent with a turned child loses shear. No crate outside `scene` uses it yet; the facade re-exports it.
- `Game::State: Clone + Serialize`; the agent `state` tool reads `Session::state_json()` at an RFC 6901 pointer ([agent engine](../../../crates/agent/src/engine.rs)); replay queries (RQ-1, RQ-2, `game::query`) read the same JSON. Events are `TickCtx::emit(kind: &'static str, id: u32, value: i32)` and `emit_at` with a position.
- Map importers (`world::import`, Tiled, LDtk, GeoJSON, Overpass) are pure parsers; the shapes and maps contract (rule 9) requires that new importers read numbers from their JSON text into integers exactly, never through `f64`.
- `FLOAT_FREE_CRATES` (`xtask/src/gate/checks/static_checks.rs`) is `fixed, sim, geom, physics, nav, world, netplay`; `game` and `scene` are not scanned. `APPROVED` has no animation crate; none is needed (decision 2).
- The atlas is a texture array: `AtlasRect` carries a `page`, and `atlas.wgsl` samples a `texture_2d_array`. `crates/render/src/capture.rs` and `crates/render/src/plan/select.rs` match `DrawItem` exhaustively, as do the frame builders. `SaveGame` requires `State: DeserializeOwned` (`crates/game/src/save.rs`). `crates/samples` depends on `linterna` with default features off and `audio` and `gamepad` on. The gate runs no wasm tests; its cross-platform hash check covers one `sim` scenario.
- Netplay (RN) requires every netplay game to pass `netplay::sync_test` (rule 8 of that contract): state that `Clone` copies exactly and nothing read from outside the tick.

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `fixed` | `Affine` (2 by 2 matrix plus translation in `Fx`, saturating), `Angle::atan2`, `Angle::from_degrees_fx`, `Fx::acos_angle`, the saturating `Fx` operations, `decimal_scaled` and `Fx::from_decimal` (exact decimal text with an optional exponent, rule 3) | none |
| `skel` (new, `--allow-new-member skel`, float-free) | The data model (`SkeletonData`, `BoneData`, `SlotData`, `Skin`, `Attachment`, `Animation`, `Timeline`, `Curve`, `IkData`, `EventData`), the `.skel.json` reader and writer and their validation, `bind`, the name registry, `Pose` evaluation, timelines and curves, `AnimState` (tracks, queues, mixing, layers), IK, events, skinning and deformation (`Geometry`), `Skeleton` (the per-instance value a game keeps in its state) with its serde and hash, `Skeleton::draw`, the bone and bounding-box queries, `skel::conformance` (library code: the fixture skeletons as `.skel.json` data, the `Puppet` test game and the golden runner) | none (`fixed`, `game`, `serde`, `serde_json`, `thiserror`; `proptest`, `netplay` and `render` dev-only) |
| `game` | `DrawItem::Mesh` (a textured triangle list, rule 20) and its place in `DrawList` | none |
| `render` | The textured mesh pipeline (`TexturedVertex`, `shaders/mesh_textured.wgsl`), layering with sprites, and per-vertex interpolation of matching mesh items (rule 21) | none |
| `scene` | `scene::follow`: a node placed at a bone's transform each tick (rule 25) | `skel` (optional, feature `skel`) |
| `devtools` | `devtools::skel_import`: the Spine JSON and DragonBones JSON readers (clean room, rule 31), the `skeletons` section of `assets.json`, and the generated `skeletons.rs` | `skel` |
| `linterna` | The `skel` feature (default on), `linterna::skel`, prelude entries | none |
| `samples` | `samples::skel_demo`, a preview game registered for the agent (rule 28); its manifest turns on `linterna/skel` | none |
| `app` | `linterna skel-bench` (rule 33) | none |
| `xtask` | `skel` in `FLOAT_FREE_CRATES` (SK-G, before the crate exists) | none |

## Glossary

- **Bone**: a node of the skeleton tree with a local transform relative to its parent (the root's is relative to the skeleton's origin). Bone 0 is the root; every other bone's parent has a lower index.
- **Setup pose**: every bone's, slot's and constraint's values as authored, before any animation.
- **Slot**: a place in the draw order attached to one bone, showing at most one attachment at a time, with a colour.
- **Attachment**: what a slot shows: a **region** (one image as a quad), a **mesh** (a textured triangle list, optionally weighted to several bones), a **point** (a position and angle, such as a gun's muzzle) or a **bounding box** (a polygon used for hit tests).
- **Skin**: a named map from (slot, attachment name) to attachment. A skeleton shows the attachments of its **skin set**: the default skin plus zero or more named skins, later ones winning.
- **Animation**: named timelines over time in integer **microseconds**.
- **Track**: one layer of the animation state; track 0 is the base, higher tracks apply after it. A track plays an **entry** (an animation with its start tick, speed, loop flag, weight and mix) and may queue more.
- **Mix**: the crossfade from a track's outgoing entry to its incoming one over a number of ticks.
- **Pose**: every bone's world transform, every slot's current attachment and colour, the draw order and the deformed vertices, at one tick.
- **Geometry**: the world-space triangles of every visible slot, ready to draw.

## Contract seam

Signatures omit visibility, derives and bodies unless they matter.

### `fixed` additions

```rust
/// A 2D affine transform: `x' = a*x + b*y + tx`, `y' = c*x + d*y + ty`. Rows of Fx; tx, ty in units.
/// No serde: `fixed` has no serde dependency, and poses are never stored (rule 11). Every method computes in i64 and
/// saturates when it narrows to Fx (rule 7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Affine { a: Fx, b: Fx, c: Fx, d: Fx, tx: Fx, ty: Fx }
impl Affine {
    const IDENTITY: Affine;
    /// Scale, then shear (x then y, as angles), then rotate, then translate (rule 6's local order).
    fn from_parts(translate: Vec2Fx, rotation: Angle, scale: Vec2Fx, shear: [Angle; 2]) -> Affine;
    fn then(self, child: Affine) -> Affine;   // self applied after child: parent.then(local) = world
    fn apply(self, p: Vec2Fx) -> Vec2Fx;
    fn apply_vector(self, v: Vec2Fx) -> Vec2Fx;
    fn inverse(self) -> Option<Affine>;       // None when the determinant is 0
    fn rotation(self) -> Angle;               // the first column's angle, atan2(c, a)
    /// `(|first column|, det / |first column|)`: a reflection puts its sign on y, so
    /// `from_parts(t, rotation(), scale(), [0, 0])` rebuilds any unsheared matrix (rule 6).
    fn scale(self) -> Vec2Fx;
}
impl Angle {
    /// The angle of (x, y), within 2^12 units of a turn (about 0.0003 degrees) of the exact angle; (0, 0) gives 0.
    /// Integer CORDIC over i64 with 32 iterations; its arctangent table is integer constants in the source.
    fn atan2(y: Fx, x: Fx) -> Angle;
    /// Degrees as Fx (signed, not wrapped), rounded to the nearest unit of a turn.
    fn from_degrees_fx(degrees: Fx) -> Angle;
    /// Degrees as Fx in (-180, 180], rounded to nearest, ties to even (rule 26's serialized rotation).
    fn to_degrees_fx(self) -> Fx;
}
impl Fx {
    /// The angle whose cosine is `self`, clamped to [-1, 1] first: `Angle::atan2(sqrt(1 - x*x), x)`.
    fn acos_angle(self) -> Angle;
    /// Exact decimal text (`-12.5`, `3e-2`, `1.25E+3`) to the nearest Fx, ties to even; never through f64.
    /// Errors on any other text and on values outside Fx's range. Is `decimal_scaled(text, 65536)`.
    fn from_decimal(text: &str) -> Result<Fx, ParseFxError>;
    /// Saturating arithmetic for code that must never wrap (rule 7): computed in i64, clamped to Fx's range.
    fn add_sat(self, o: Fx) -> Fx;
    fn sub_sat(self, o: Fx) -> Fx;
    fn mul_sat(self, o: Fx) -> Fx;   // floors, like `*`, then clamps
    fn div_sat(self, o: Fx) -> Fx;   // floors; division by zero gives the signed maximum (or 0 for 0 / 0)
}
/// A saturation counter (rule 7). Each `*_sat` and `Affine` method has a counted form taking `&mut Sat`
/// (`Fx::add_sat_c(self, o, &mut Sat)`, `Affine::then_c(self, child, &mut Sat)`, and so on), which adds one per
/// clamp; the plain forms call them with a throwaway counter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sat(pub u32);
/// Exact decimal text times `scale`, rounded to the nearest integer, ties to even; never through f64. Seconds to
/// microseconds is `decimal_scaled(text, 1_000_000)`; a uv in 0..1 is `decimal_scaled(text, 65535)`.
fn decimal_scaled(text: &str, scale: i64) -> Result<i64, ParseFxError>;
/// The exact product of two decimal texts times `scale`, rounded once to the nearest integer, ties to even (rule 3:
/// a length times the asset's `scale`).
fn decimal_product_scaled(a: &str, b: &str, scale: i64) -> Result<i64, ParseFxError>;
```

### `skel` data (immutable, shared)

```rust
/// A loaded skeleton. Built once (from `.skel.json` text or generated code) and shared as `&'static`.
struct SkeletonData {
    name: String,
    bones: Vec<BoneData>,           // parent before child, root first
    slots: Vec<SlotData>,           // setup draw order
    skins: Vec<Skin>,               // skins[0] is "default"
    animations: Vec<Animation>,     // sorted by name
    ik: Vec<IkData>,                // application order
    events: Vec<EventData>,
    source: Option<String>,         // the importer and source format version, part of the canonical text (rule 31)
    fingerprint: u64,               // rule 4; computed (and recomputed by `bind`), never written to the file
}
struct BoneData {
    name: String,
    parent: Option<u16>,
    length: Fx,
    setup: Local,                   // translate, rotation (Fx degrees), scale, shear (Fx degrees)
    inherit: Inherit,               // Normal, OnlyTranslation, NoRotation, NoScale (rule 6's formulas)
}
struct Local { x: Fx, y: Fx, rotation: Fx, scale_x: Fx, scale_y: Fx, shear_x: Fx, shear_y: Fx }
struct SlotData { name: String, bone: u16, color: Rgba, attachment: Option<String> }
struct Skin { name: String, attachments: BTreeMap<(u16 /* slot */, String), Attachment> }
enum Attachment {
    Region { sprite: SpriteRef, frame: u16, local: Local, half: Vec2Fx, color: Rgba },
    Mesh { sprite: SpriteRef, frame: u16, uvs: Vec<[u16; 2]>, triangles: Vec<[u16; 3]>, vertices: MeshVertices,
           hull: u16, color: Rgba },
    Point { x: Fx, y: Fx, rotation: Fx },
    BoundingBox { vertices: MeshVertices },
}
enum MeshVertices {
    /// Positions in the slot bone's space.
    Plain(Vec<Vec2Fx>),
    /// Per vertex, 1 to 4 (bone, position in that bone's space, weight); weights sum to Fx::ONE exactly (rule 5).
    Weighted(Vec<Vec<(u16, Vec2Fx, Fx)>>),
}
/// An image by name, bound to the game's atlas by `SkeletonData::bind` (rule 29); `None` until bound.
struct SpriteRef { name: String, id: Option<SpriteId> }
struct Animation { name: String, duration_us: u32, timelines: Vec<Timeline> }
/// Every numeric timeline has one channel, so each channel has its own keys and its own curves (rule 8); importers
/// split a format's combined timelines (Spine's `translate`, `scale`, `shear`, `rgba`) into channels.
enum Timeline {
    Bone { bone: u16, channel: BoneChannel, keys: Vec<Key> },   // Rotate, X, Y, ScaleX, ScaleY, ShearX, ShearY
    Color { slot: u16, channel: ColorChannel, keys: Vec<Key> }, // R, G, B, A, values 0..=255 as raw integers
    Attachment { slot: u16, keys: Vec<(u32, Option<String>)> },
    Deform { slot: u16, skin: u16, attachment: String, keys: Vec<DeformKey> },
    DrawOrder { keys: Vec<(u32, Option<Vec<u16>>)> },     // None restores setup order
    IkMix { constraint: u16, keys: Vec<Key> },
    IkBend { constraint: u16, keys: Vec<(u32, bool)> },
    Event { keys: Vec<(u32, u16 /* event */, EventValues)> },
}
/// One channel's key: its time, its value in the channel's unit (raw Fx for bone channels and IK mix, an integer
/// 0..=255 for colour), and the curve from this key to the next.
struct Key { time_us: u32, value: i64, curve: Curve }
struct DeformKey { time_us: u32, offsets: Vec<Vec2Fx>, curve: Curve }   // the curve's values run 0..=65536
enum Curve {
    Linear,
    Stepped,
    /// A cubic Bezier from this key to the next. `control` is what the file holds: the two absolute control points
    /// `(time_us, value)` in the channel's unit, so overshoot and equal-valued keys need no special case. `baked` is
    /// derived at load by integer de Casteljau (rule 8), never written, and equal for equal `control`.
    Bezier { control: [(u32, i64); 2], baked: [(u32, i64); 15] },
}
struct IkData { name: String, bones: Vec<u16> /* 1 or 2, parent first */, target: u16, mix: Fx, bend_positive: bool }
struct EventData { name: String, int: i32, string: Option<String> }
struct EventValues { int: i32, string: Option<String> }

impl SkeletonData {
    /// Reads `.skel.json` (rule 2), validates (rule 5) with `known_sprite` deciding which image names exist, and
    /// bakes curves. Sprites stay unbound, so the asset tool, which has names but no atlas, validates through this too.
    fn from_json(text: &str, known_sprite: &dyn Fn(&str) -> bool) -> Result<SkeletonData, SkelError>;
    /// Binds every `SpriteRef` to the game's atlas; an unknown name is `SkelError::Sprite`. Generated code calls it.
    fn bind(&mut self, resolve: &dyn Fn(&str) -> Option<SpriteId>) -> Result<(), SkelError>;
    fn to_json(&self) -> String;                       // canonical; from_json(to_json(d)) == d
    fn bone(&self, name: &str) -> Option<BoneId>;
    fn slot(&self, name: &str) -> Option<SlotId>;
    fn animation(&self, name: &str) -> Option<AnimId>;
    fn skin(&self, name: &str) -> Option<SkinId>;
}
/// A static handle used in game state; serializes as the skeleton's name and deserializes through the registry
/// (rule 26).
/// Equality, ordering and `Debug` compare and print the name and fingerprint, never the pointer, so a skeleton that
/// round-trips through serde is equal to the original.
#[derive(Clone, Copy)]
struct SkeletonId(&'static SkeletonData);
impl SkeletonId {
    /// Leaks bound, validated data to `&'static` (generated `skeletons.rs` calls this once per skeleton).
    fn leak(data: SkeletonData) -> SkeletonId;
}
impl PartialEq for SkeletonId { /* name and fingerprint */ }
impl Eq for SkeletonId {}
impl Debug for SkeletonId { /* name and fingerprint */ }
/// Typed indices into one `SkeletonData`, each carrying the low 32 bits of its fingerprint so a debug build catches an
/// id used with another skeleton (error behavior).
struct BoneId(u16, u32); struct SlotId(u16, u32); struct AnimId(u16, u32); struct SkinId(u16, u32);
struct IkId(u16, u32); struct EventId(u16, u32);
/// The process-wide name table for deserializing (rule 26). Registration is idempotent; generated `skeletons.rs`
/// has `register()`, which registers every skeleton of the game. Lookups are read-only and never part of a tick's
/// result, so they cannot affect determinism.
fn register(data: SkeletonId);
fn lookup(name: &str, fingerprint: u64) -> Result<SkeletonId, SkelError>;   // rule 26's order
```

### `skel` per instance (lives in `Game::State`)

```rust
/// One animated character. `Clone` copies everything; the pose is derived, never stored (rule 11).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Skeleton {
    data: SkeletonId,
    instance: u32,                  // the event id it emits with (rule 16)
    skins: Vec<SkinId>,             // the skin set after "default" (rule 9)
    anim: AnimState,
    ik_targets: Vec<Option<Vec2Fx>>,// per IkData: a game-set target in skeleton space, overriding the target bone
    slot_overrides: Vec<(SlotId, Option<String>)>,  // a game's attachment swaps, applied after animation
    flip_x: bool,
    flip_y: bool,
    tick_rate: u32,
}
/// Serialized through `Skeleton`'s own serde (rule 26), with animations by name and `Fx` as raw integers.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AnimState { now: u32 /* tick of the last update */, tracks: Vec<Track> }
#[derive(Clone, Debug, PartialEq, Eq)]
struct Track {
    current: Option<Entry>,
    previous: Option<Entry>,
    queue: VecDeque<Entry>,
    mix_start: u32,                 // tick the running mix began (rule 14); meaningful while `previous` is Some
    mix_ticks: u32,                 // its length; a `clear` sets both with no current entry
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    animation: AnimId,
    start: u32,                     // tick the entry began (rule 12)
    speed: Fx,                      // 1.0 is authored speed; 0 holds; negative is clamped to 0
    looping: bool,
    weight: Fx,                     // 0..=1, the track's alpha for this entry
    blend: Blend,                   // Replace or Add (rule 14)
    mix_ticks: u32,                 // crossfade length when this entry replaces the previous one
    delay: u32,                     // queued entries only (rule 13)
    queued_at: u32,                 // `now` when `queue` was called (rule 13); equal to `start` for `set`
    start_events_owed: bool,        // events that belong to `start` itself are still to be emitted (rule 16)
}
enum Blend { Replace, Add }

impl Skeleton {
    /// `now` is the tick the skeleton is created at (a game passes `ctx.tick()`), so mutators called before its first
    /// `update` act at the right tick (rule 13).
    fn new(data: SkeletonId, instance: u32, tick_rate: u32, now: u32) -> Skeleton;
    /// The mutators act at `anim.now` (the tick of the last `update`): a game calls `update` first in its tick, then
    /// these (rule 13).
    fn set(&mut self, track: usize, animation: AnimId, play: TrackPlay);   // replaces and clears the queue
    fn queue(&mut self, track: usize, animation: AnimId, play: TrackPlay); // after the last queued or current entry
    fn clear(&mut self, track: usize, mix_ticks: u32);                     // mixes the track out to nothing
    fn set_skins(&mut self, skins: &[SkinId]);
    fn set_attachment(&mut self, slot: SlotId, name: Option<&str>);
    fn set_ik_target(&mut self, ik: IkId, target: Option<Vec2Fx>);
    /// Advances to `ctx.tick()`: finishes and promotes entries, ends mixes, and emits every event that belongs to a
    /// tick in (previous now, now] with `ctx.emit`, in rule 16's order. Called once per tick from `Game::tick`.
    fn update(&mut self, ctx: &mut TickCtx);
    /// Same as `update` for code without a `TickCtx` (tests, tools); returns the events instead.
    fn advance(&mut self, tick: u32, out: &mut Vec<FiredEvent>);
    /// The pose at `now` (rule 11). Pure; costs one full evaluation, so a tick that reads several bones calls it once.
    fn pose(&self) -> Pose;
}
struct Pose {
    bones: Vec<Affine>,                       // skeleton space
    slots: Vec<SlotPose>,                     // attachment name and colour per slot
    draw_order: Vec<SlotId>,
    deforms: Vec<Option<Deform>>,              // per slot: the skin, attachment and offsets of its deform
    saturations: u32,                         // rule 7
}
impl Pose {
    fn bone(&self, bone: BoneId) -> Affine;
    fn point(&self, skeleton: &Skeleton, slot: SlotId) -> Option<(Vec2Fx, Angle)>;        // a point attachment
    fn bounds(&self, skeleton: &Skeleton, slot: SlotId) -> Option<Vec<Vec2Fx>>;           // a bounding box polygon
    fn contains(&self, skeleton: &Skeleton, p: Vec2Fx) -> Option<SlotId>;                // first box containing p
    fn geometry(&self, skeleton: &Skeleton) -> Geometry;                                 // rule 18
}
/// Named `TrackPlay`, not `Play`, because the facade's prelude already has `linterna::Play` (the window runner).
struct TrackPlay { looping: bool, speed: Fx, weight: Fx, blend: Blend, mix_ticks: u32, delay: u32 }
/// `tick` is the tick the event belongs to (rule 16), whichever `update` emitted it.
/// `name` is the event's name or `skel.complete` / `skel.loop`; `event` is `None` for those two.
struct FiredEvent { name: &'static str, event: Option<EventId>, track: u8, tick: u32, time_us: u32, values: EventValues }
impl Skeleton {
    /// Draws `pose`'s geometry at `at` (skeleton space to world: translate only; turn or scale by setting the root
    /// bone), one `DrawItem::Mesh` per visible slot in draw order, in `space`, with `snap` passed to every item (a
    /// game sets it on the tick a character teleports), ids `ids.take(slot count)` with slot `i` at `base + i`, so
    /// the same slot keeps its id across ticks (rule 21). Attachments whose sprite is unbound (data that never went
    /// through `bind`, as in `skel`'s own tests) draw nothing; everything else in the pose is unaffected.
    fn draw(&self, pose: &Pose, at: WorldPos, space: Space, snap: bool, layer: i8, tint: Rgba, ids: &mut DrawIds,
            out: &mut DrawList);
    /// Bones as lines and bounding boxes as outlines, for debugging.
    fn draw_bones(&self, pose: &Pose, at: WorldPos, id: u32, out: &mut DrawList);
}
impl HashState for Skeleton { /* rule 27 */ }
/// One shape for agents and saves (rule 26): names, tracks and a derived "bones" map that deserialization skips.
impl Serialize for Skeleton { /* ... */ }
impl<'de> Deserialize<'de> for Skeleton { /* through `lookup`; refuses unknown names */ }
```

### `game` and `render` additions

```rust
// game::DrawItem gains:
/// Textured triangles: `points` are offsets from `origin` in world units, `uvs` are positions inside the frame's
/// atlas rectangle (0 is its left or top edge, 65535 its right or bottom edge), `indices` three per triangle, either
/// winding. Indices are `u16` (not `Polygon`'s `u32`) because a skeleton mesh has at most 4096 vertices (rule 5),
/// which halves the list's size.
/// Drawn with sprites and fills by `layer`. Clear tint draws nothing.
Mesh {
    origin: WorldPos,
    sprite: SpriteId,
    frame: u16,
    points: Vec<Vec2Fx>,
    uvs: Vec<[u16; 2]>,
    indices: Vec<u16>,
    tint: Rgba,
    layer: i8,
},
// render:
#[repr(C)] struct TexturedVertex { pos: [f32; 2], uv: [f32; 2], page: u32, color: u32 }  // page: the atlas array layer
/// Test seam for rule 21: the points `build_frame` would draw for `curr`'s mesh item `i` at fraction `t`.
fn interpolated_mesh_points(prev: &DrawList, curr: &DrawList, i: usize, t: f32) -> Option<Vec<[f32; 2]>>;
```

## Fixed rules

### Data

1. **One data model, many sources.** `SkeletonData` is the only thing the runtime reads. Every source (the `.skel.json` file, the Spine and DragonBones importers, a skeleton built in code by an agent or a test) produces it, and the importers produce it by writing `.skel.json` that `from_json` then reads, so the runtime has exactly one parser and one validator.
2. **The format.** `.skel.json` is UTF-8 JSON documented in `docs/skeleton-format.md` (written in SK-3): a `version` (1), the skeleton name, an optional `source`, and arrays for bones, slots, skins, IK, events and animations in the field order of the seam. Every number is a JSON integer: a raw `Fx` (65536 is one unit or one degree), a microsecond time, a colour channel 0..=255, a uv 0..=65535 or an index; no fractions appear in the file. Unknown fields are errors. `to_json` writes it canonically (fixed field order, no optional whitespace), so a round trip is byte-identical. The fingerprint is not written to the file.
3. **Numbers from other formats are read exactly.** Importers read every number from its JSON text (`serde_json`'s `RawValue`) through `fixed::decimal_scaled`, ties to even, never through `f64`: lengths with `decimal_product_scaled(text, asset_scale, 65536)` (the asset's `scale` is itself exact decimal text, and the product is rounded once), degrees with scale 65536 and never multiplied by the asset scale, seconds with scale 1,000,000 (microseconds), uvs in 0..1 with scale 65535, colours from hex text. Vertex weights are converted each to the nearest raw unit and then the residue (`Fx::ONE` minus their sum) is added to the largest weight (ties to the lowest bone index), so the weights of every vertex sum to exactly `Fx::ONE` as rule 5 requires; the format document says so. So the same export gives the same `.skel.json` on every machine, and a reviewer can diff it.
4. **Fingerprint.** `fingerprint` is a 64-bit hash (the engine's `StateHasher`) of the canonical `.skel.json` bytes, followed, once `bind` has run, by what every sprite reference is bound to, in order (its frame count and frame rectangles), and then the page bytes of every atlas those references use, in order of first use: the bindings content, never a pointer, so the fingerprint is the same in every process; so the same skeleton bound to two atlases (or bound and unbound) has two fingerprints and never shares a registry entry (rule 26). It goes into every `Skeleton`'s hash (rule 27), so two builds of a game whose skeleton data differ never agree on a state hash, and a replay recorded with one skeleton does not verify with another.
5. **Validation.** `from_json` refuses, with `SkelError` naming the item: a bone whose parent is not a lower index; more than 1024 bones, slots, attachments per skin, timelines per animation or keys per timeline; more than 4 weights on a vertex, weights that are not positive or that do not sum to exactly `Fx::ONE`; an index past its array; a mesh with more than 4096 vertices or 8192 triangles, or an index past its vertices; uvs whose count differs from the vertices'; keys not in strictly increasing time; a key past `duration_us`; a `duration_us` over 3600 s; a deform key whose length differs from the mesh's vertices; an IK with 0 or more than 2 bones, whose two bones are not parent and child, or whose target bone is one of its bones or descends from them; an image name `known_sprite` refuses (rule 29); a duplicate name in any list; an inherit mode, timeline or attachment kind this contract does not define. Validation never panics and never allocates more than a constant times the input's size.
6. **Bone transforms.** A bone's local transform is the `Affine` of its `Local`: scale by `(scale_x, scale_y)`, then shear (the x axis turned by `shear_x` and the y axis by `shear_y`, each added to that axis's direction), then rotate by `rotation`, then translate by `(x, y)`. Let the parent's world transform have linear part `P` and translation `t`, and the local have linear part `L` and translation `l`. The child's world translation is always `P*l + t`; its linear part is, by `inherit`:
   - `Normal`: `P*L`.
   - `OnlyTranslation`: `L`.
   - `NoRotation`: `D*L`, where `D = [[sx, 0], [0, sy]]`, `sx` is the length of `P`'s first column and `sy = |det P| / sx` (0 when `sx` is 0). The parent's rotation, shear and reflection are dropped and its scale kept.
   - `NoScale`: `R*L`, where `R` is the rotation by `Affine::rotation(P)` (the angle of `P`'s first column), times `[[1, 0], [0, -1]]` when `det P < 0`. The parent's scale and shear are dropped and its rotation and reflection kept.
   The root's parent is the identity; flips are applied after the whole pose is computed (rule 18), so no inherit mode can drop them. These definitions are this engine's own; for unsheared, uniformly scaled parents they agree with what animators expect from Spine's modes of the same names, and the importer documents any case where a source format differs. Spine's `noScaleOrReflection` mode is refused like any other unsupported feature (rule 31).
7. **Fixed-point only, and nothing wraps.** `skel` is in `FLOAT_FREE_CRATES` (SK-G lands before the crate). `skel` never uses `Fx`'s `+`, `-`, `*` or `/` operators, which wrap on overflow: nor `Fx::add`, `sub`, `mul` and `div`, nor any other `core::ops` impl of `Fx` or `Vec2Fx` (`Neg`, `+=`, `-=`, `*=`, `/=`, `Vec2Fx`'s `+`, `-` and `* Fx`), all of which wrap: every arithmetic step goes through the counted forms of `Fx::add_sat`, `sub_sat`, `mul_sat`, `div_sat` or `Affine`'s methods, which compute in i64 and saturate when they narrow (multiplication and division floor, as `*` and `/` do). A saturation is deterministic; `pose()` threads one `Sat` through the evaluation and stores it as `Pose::saturations` and `skel-bench` reports them, so a skeleton authored at too large a scale is visible.

### Timelines and curves

8. **Curves.** A key's curve runs from that key to the next key of the same channel. With `f = (t - t0) / (t1 - t0)` computed in i64: `Linear` gives `v0 + (v1 - v0) * f`; `Stepped` gives `v0`; `Bezier` gives the linear interpolation, by time, between the two neighbouring points of the polyline `(t0, v0), p1..p15, (t1, v1)` that contain `t` (found by binary search on time). The 15 `baked` points are computed once at load from `control`, the two absolute control points (times in microseconds, values in the channel's unit), by integer de Casteljau at parameters 1/16 to 15/16, in i64 with 32 fraction bits, rounded to nearest, ties to even, and then clamped to `[t0, t1]` in time and made non-decreasing by taking a running maximum, so a malformed curve can never send the search backwards or past the next key. A segment of zero length in time takes its later point's value, so nothing divides by zero. Before a channel's first key it gives that key's value; after its last, its last. A deform key's curve uses values 0..=65536 as the fraction applied to every vertex.
9. **Skins.** A slot's attachment named `n` resolves through the skin set from the last named skin back to `default`; the first that has `(slot, n)` wins. A missing attachment shows nothing and is not an error at run time (validation already checked the setup pose's names against the default skin).
10. **Timeline values.** Rotation values are degrees as raw `Fx`, added to the setup rotation and interpolated numerically, not by shortest arc, so keys at 0 and 350 turn 350 degrees as authored. X, Y, ShearX and ShearY add to setup; ScaleX and ScaleY multiply setup (`setup * key`). Colour channels interpolate in i64 and round to nearest, ties to even, and multiply the slot's setup colour per channel (`setup * key / 255`). Attachment, draw-order and IK bend keys are stepped. Deform keys hold one offset per mesh vertex, in the slot bone's space for a plain mesh and in skeleton space (added after skinning) for a weighted one, interpolated per vertex by the curve's fraction. IK mix interpolates.

### Animation state

11. **The pose is derived, not stored.** `Skeleton` holds only what the game and the animation state decide (data handle, skins, tracks, IK targets, overrides, flips, tick rate); `pose()` computes everything else from them at `anim.now`. So state stays small for rollback and saves, and a pose can never disagree with the state that produced it. A game that needs a bone in `tick` calls `pose()` once and reads from it.
12. **Time from ticks.** An entry's elapsed time at tick `n >= start` is the `u64` `elapsed_us = floor((n - start) * 1_000_000 * speed_raw / (65536 * tick_rate))`, computed in i128 from the integer tick count and never accumulated, so it does not drift however long it plays (and 0 for `n < start`, which cannot happen through the API). `tick_rate` is the one `Skeleton::new` was given (generated code passes `G::TICK_RATE`), kept in the skeleton because `TickCtx` does not carry it. A looping entry's animation time is `elapsed_us mod duration_us` (always 0 for a duration of 0); a non-looping entry's is `min(elapsed_us, duration_us)`, and it is **complete** from the first tick whose `elapsed_us >= duration_us`, its **end tick** (a non-looping entry at speed 0, or of duration 0 at speed 0, has no end tick and is never complete).
13. **Tracks and queues.** Tracks (at most 16) apply in index order on top of the setup pose. The mutators act at `now = anim.now`:
    - `set` clears the track's queue and makes the new entry current with `start = queued_at = now` and `start_events_owed = true`. If the track had a current entry and `mix_ticks > 0`, that entry becomes `previous` (an older `previous` is dropped: never three at once) and the track's `mix_start = now`, `mix_ticks` = the new entry's; otherwise (a cut) the old entry is dropped, and so is any older `previous` still mixing out.
    - `queue` appends an entry with its `delay` and `queued_at = now`. Its **promotion tick** is `max(rule tick, queued_at)`, where the rule tick is: behind a non-looping entry with an end tick, `end + delay`; behind a looping entry, `start_of_that_entry + delay` (a looping entry plays until something replaces it, so `delay` is the time it plays first); behind an entry with no end tick, never; on an empty track, `now + delay`. (The entry it is behind is the last queued entry, whose own start is its promotion tick, or else the current one.) So an entry never starts before it was queued. If the promotion tick equals `now` and the entry is first in the queue, `queue` promotes it at once exactly as `set` would, owing its start events.
    - `set` on a track that `clear` left mixing out (no current entry, a `previous`) keeps that `previous` when the new entry's `mix_ticks > 0` and restarts the mix at `mix_start = now` with the new entry's `mix_ticks`, so the new entry fades in over the old one; the old entry's share returns to full at the restart (its fade toward nothing is not remembered), a known jump the guide notes; with `mix_ticks = 0` it drops it.
    - `clear` makes the current entry `previous` with `mix_start = now` and the given `mix_ticks`, toward nothing (the lower tracks' pose), and empties the track's current entry and queue. With `mix_ticks = 0` it drops the entry and any older `previous` still mixing out.
    - `update` to tick `n` promotes, in order, every queued entry whose promotion tick is at most `n`, each at its own promotion tick as `start` and mixing from the entry before it exactly as `set` at that tick would (but with `start_events_owed = false`, since that tick lies in the range the same `update` emits, rule 16); it drops `previous` once `n` reaches `mix_start + mix_ticks`.
    Every start, end and mix boundary is therefore a function of entries' own ticks, never of when `update` was called, so `update` called every tick and `update` called once after a gap give equal `AnimState` and the same `FiredEvent`s (test 10).
14. **Blending.** A track's result for each channel is computed from the pose the lower tracks left, `base`. First each of the track's entries (current and, during a mix, previous) gives its own **result** for the channel:
    - an entry that does not key the channel, or an absent entry (after `clear`), gives `base`;
    - a **Replace** entry with value `v` and weight `w` gives `base + (v - base) * w` (rotation along the shortest arc between the two angles, so a blend never spins the long way);
    - an **Add** entry gives `base + (v - setup) * w` for rotation, X, Y, ShearX and ShearY, and `base * (1 + (key - 1) * w)` for scale, using the timeline's key multiplier `key` directly (so `v = setup * key` is never divided back). Colour, attachment, draw order, deform and IK keys are ignored on Add entries. Deform offsets mix per offset, a side with no deform counting as zero offsets of the other's attachment (so a deform fades out rather than jumping); deforms of two different attachments switch whole by the attachment rule below.
    Without a mix, the track's value is the current entry's result. During a mix at fraction `r = (n - mix_start) / mix_ticks` (in Fx, 0 to 1), it is `R_prev + (R_cur - R_prev) * r` (shortest arc for rotation). Blending each entry's full result and then the results means a channel only one entry keys fades between `base` and that entry's result, two entries of different blend modes cross without a jump at either end, and a `clear` fades to `base`.
    - Attachment and draw-order keys apply only from the entry whose share is more than one half, or the current one at exactly one half: the previous entry while `r < 1/2`, the current one from `r >= 1/2`; outside a mix, only when the entry's weight is at least one half. Swaps therefore happen once, never flicker.
    Channels a track's entries do not key leave `base` unchanged, which is how an upper-body aim on track 1 layers over a walk on track 0.
15. **Evaluation order.** `pose()`: start from the setup pose; for each track in order apply rule 14; apply the game's slot overrides; compute world transforms in bone order (rule 6, unflipped); apply IK constraints in data order (rule 17), each recomputing the world transforms of its bones' subtrees; then apply the flips to every world transform (rule 18). Deforms and skinning (rule 18) read these flipped transforms. Every step is integer arithmetic in a fixed order, so the pose is a pure function of the `Skeleton` value.

### Events, IK, geometry

16. **Frame events.** An entry's event keys are the times its playhead passes. For a non-looping entry, a key at time `k` belongs to the first tick `n` whose `elapsed_us >= k`; for a looping entry with duration `D > 0`, the key belongs, for each loop `L >= 0`, to the first tick whose `elapsed_us >= L*D + k` (a key at `D` and a key at 0 are distinct keys, so both fire at a wrap). An entry fires the keys that belong to ticks from its `start` (inclusive) up to the tick it stops being current or mixing-out-above-half (rule 14's share), and a mixing-out entry fires only while `r < 1/2` (the same split as rule 14's attachment keys, so at `r = 1/2` exactly the current entry owns events). An entry replaced by `set` at `now` owns its keys at ticks up to and including `now` (emitted by the `update` that reached `now`); after that it fires only while it mixes out with `r < 1/2`. `skel.complete` (value: the track index) belongs to a non-looping entry's end tick, once; `skel.loop` (value: the track index) belongs to each tick at which a looping entry's `elapsed_us` first reaches a multiple `L*D`, `L >= 1`, once per loop. `update` to tick `n` emits every event that belongs to a tick in `(previous now, n]`, plus, for each entry with `start_events_owed`, the events that belong to its `start` tick (which is the previous `now`, since `set` and an immediate `queue` start entries at `now`), after which the flag is cleared; so a key at 0 and the `skel.complete` of a zero-length entry started by `set` fire exactly once, on the next `update`, whether it comes one tick later or many. An entry that is cut (replaced, or cleared, without a mix) before that `update` owes nothing: it never played a tick, and the state keeps no record of it. An entry that mixes out instead keeps its flag and fires its start tick's events on the next `update`. At tick `u32::MAX` every tick has had its events, so a later `update` there emits only owed start events. Events are sorted by (tick, track, entry start tick (older first, so entries dropped inside one long `update` still sort), entry sequence (the order entries became current on that track, so two entries with one start tick still sort), absolute time, loop index, kind, key order), where the absolute time of a key at `k` in loop `L` is `L*D + k`, a key's loop index is `L`, `skel.loop` for the wrap into loop `L` has absolute time `L*D` and loop index `L - 1`, `skel.complete` has absolute time `D` and loop index 0, and kind puts keys before `skel.loop` and `skel.complete`; so at a wrap the key at `D` fires, then `skel.loop`, then the key at 0 of the next loop, with `ctx.emit(name, instance, int)`, where `name` is borrowed from the `&'static SkeletonData` and so is `&'static str`; `advance` returns the same list as `FiredEvent`s with their ticks and string values. There is no cap: a long jump fires every event it passed, which is bounded by the keys times the loops the jump covers.
17. **IK.** One-bone IK turns the bone so its x axis points at the target; two-bone IK solves the parent and child rotations with the law of cosines (`Fx::acos_angle` on the clamped cosine) so the point at the child bone's `length` along its x axis reaches the target, or points at it when out of reach. The solve runs before the flips (rule 15), in the space of the parent bone's own parent (the grandparent; the root's parent is the identity), so a reflected ancestor mirrors the bend with the character rather than flipping it to the other side: `bend_positive` is the sign of the child's rotation relative to the parent in that space. The target is mapped into that space by the inverse of the grandparent's world transform; bone lengths are the distances in that space from the parent's origin to the child's origin and from the child's origin to the point at its `length` along its x axis, taken from the animated pose; the solved angles are angles in that space. The parent's local rotation becomes its animated local rotation plus the difference between its solved and animated x-axis angle in that space; the child's turn is found in the parent's solved frame (the wanted direction and the child's x axis, both mapped back through the parent's linear part), so a reflected or unevenly scaled parent bone still aims the child at the target. Under uneven scale on the parent bone a turned child changes length, so the tip then points at the target rather than reaching it exactly. IK bones must inherit `Normal` (rule 5 refuses other modes on them, since a local rotation turns a bone in its parent's frame only then). Under a sheared or non-uniformly scaled grandparent this is exact in the grandparent's space and approximate in world space, which the guide states. `mix` blends from the animated rotations to the solved ones along the shortest arcs. The target is the game's `ik_targets[i]` when set (given in flipped skeleton space like every pose value, and mapped back through the flips, which are their own inverse, before solving), else the target bone's unflipped world position. Shear and non-uniform scale on IK bones are left as animated and only rotations are solved (Spine's stretch, compress and softness are not supported, decision 7). With the target at the parent's position the animated pose is kept.
18. **Skinning, geometry and flips.** `flip_x` and `flip_y` are the reflection `F = [[fx, 0], [0, fy]]` (`fx, fy` each 1 or -1) applied after the pose is computed: every bone's world transform becomes `F` then that transform (`F.then(world)`), and since skinning, deforms, regions, points and bounding boxes are computed from these transforms, every pose value (bones, points, bounding boxes, geometry, the serialized `bones`, scene following) is in flipped skeleton space, consistently, whatever a bone's inherit mode. Deform offsets of weighted meshes, which are in skeleton space, are mapped through `F` too. A deform timeline applies only while its slot shows its attachment from its skin (through the skin set), so an animation that deforms several attachments of one slot keeps the shown one's deform. A plain mesh vertex is its slot bone's world transform applied to `position + deform offset`; a weighted vertex is `sum(weight * bones[b].apply(position))` over its influences, summed in i64 and saturated, plus its deform offset. A region is the quad of its `half` extent under `bone_world * local`, uvs at the frame's corners. `Geometry` holds per visible slot (in draw order, attachment showing, colour alpha above 0) the sprite and frame, the points in skeleton space, the uvs and triangles as stored, and the slot colour times the attachment colour (`a * b / 255` per channel, rounded to nearest).
19. **Bounding boxes and points for play.** `Pose::bounds`, `contains` and `point` use the same skinned positions as `geometry`, so a sword's hit box is exactly where it is drawn at that tick. `contains` tests boxes from the top of the draw order down and returns the first that contains the point, by the even-odd rule with integer cross products; a point on an edge counts as inside.

### Drawing and interpolation

20. **Textured meshes in the draw list.** `DrawItem::Mesh` draws its triangles sampling the given sprite frame's atlas rectangle at the vertex uvs, multiplied by `tint` (straight alpha, as `Sprite`), in world or screen space like the other items, sorted with sprites, fills and text by `layer` then list order. The renderer accepts either winding and never culls. A mesh whose index count is not a multiple of 3 draws its whole triangles only; one with an index past its points or a uv count different from its point count draws nothing; neither panics. `DrawList::duplicate_ids` and the material, clip and space bookkeeping treat it like any other item. Materials do not apply to meshes in v1 (render targets and shaders contract scope).
21. **Interpolation is drawing only.** The renderer pairs a `Mesh` with the previous tick's item of the same id and space, as for other items; when both have the same sprite, frame, point count and indices, it moves each point by `t` from its previous to its current position (in `f32`, presentation only), and the origin as for other items; otherwise it draws the current mesh unmoved. A `snap` mesh never moves. Nothing the game, the session, the hash or a replay sees depends on `t`, so a skeleton drawn at 30 or 240 frames per second plays the same game. `Skeleton::draw` takes `ids.take(slot_count)` and gives slot `i` the id `base + i`, so a slot keeps its id across ticks while its attachment keeps its shape.
22. **One atlas.** Attachments name sprites in the game's own atlas (rule 29); a skeleton cannot bring a second atlas, because only the frame's first atlas draws. The asset tool packs a skeleton's images with the game's others.

### Integration

23. **No change for games that do not use it.** A game without skeletons draws, hashes and replays exactly as before; `DrawItem::Mesh` is a new variant, and every existing renderer golden stays byte-identical.
24. **Netplay.** A `Skeleton` is a plain `Clone` value with no hidden caches, so a game that keeps skeletons in its state passes `netplay::sync_test` (test 23) and rolls back exactly.
25. **Scene.** Behind `scene`'s optional `skel` feature (enabled by `linterna/skel`), `scene::follow` places a scene node at a bone's transform: `Scene::follow_bone(node, pose, bone, at)` sets the node's local transform each tick from `Pose::bone` and `at`, decomposing the affine into the scene's translation, rotation (`Affine::rotation`) and scale (`Affine::scale`, with a reflection as a negative y scale, so the node is mirrored, not turned round); shear is dropped, since `scene::Transform` cannot hold it (stated in the API docs). Nodes so placed carry swords, hats or particles with a character.
26. **One serialized shape for agents and saves.** `Skeleton` serializes as `{ "skeleton": name, "fingerprint", "instance", "tick_rate", "skins": [names], "tracks": [{ "current", "previous", "queue", "mix_start", "mix_ticks" } with every `Entry` field written (`animation` by name, `start`, `speed`, `looping`, `weight`, `blend`, `mix_ticks`, `delay`, `queued_at`, `start_events_owed`) and `Fx` as raw integers], "now", "ik_targets", "overrides": [[slot name, attachment]], "flip_x", "flip_y", "bones": { name: { "x", "y", "rotation", "scale_x", "scale_y" } } }`, where `bones` is the pose at `now`, computed during serialization (world values as raw `Fx`, rotation in degrees as raw `Fx` from `Affine::rotation` and `Angle::to_degrees_fx`, scale from `Affine::scale`). So the agent `state` tool and replay queries can read `/hero/bones/hand_r/y` at any tick. `Deserialize` reads the same shape, skips `bones`, and resolves the skeleton through the registry (`skel::lookup`): an exact (name, fingerprint) match first; failing that, the one registered skeleton with that name, so a save survives an edited skeleton or a reordered atlas (the state's hash then differs from the saved one, as for any data change, and `SaveGame::migrate` decides what to keep). It refuses a name with no registered skeleton or with several, any skin, animation or slot name the data lacks, and an `ik_targets` length that differs from the data's IK count. `register` is idempotent and keyed by (name, fingerprint), which covers the binding (rule 4). A game calls its generated `skeletons::register()` in `init`, which covers replays and new sessions; `SaveGame::prepare` covers saves, whose state is deserialized before any `init` runs. Saves are loaded by the engine before any game code runs, so `game` gains a default no-op hook, `SaveGame::prepare()`, which `SaveFile::of` and `SaveFile::into_session` call first (step SK-12p); a game with skeletons implements it as `skeletons::register()`, and its saves then load in a fresh process.
27. **Hashing.** `HashState for Skeleton` writes the data fingerprint, the instance, the tick rate, the skin set, the full `AnimState`, IK targets, overrides and flips, so two states hash equal only when their poses are equal for the same data. The pose itself is not hashed (it is derived); the golden tests (rule 30) pin its derivation.
28. **Facade, samples and agent.** The `linterna` facade gains a default-on `skel` feature with `linterna::skel` and prelude entries for `Skeleton`, `SkeletonId` and `TrackPlay`. `samples::skel_demo` is a preview game with one skeleton walking, aiming on a layer, reaching with IK and firing footstep events; `crates/samples/Cargo.toml` turns on `linterna`'s `skel` feature (it depends on the facade with default features off), and the demo is registered in `crates/app/src/registry.rs` as a preview so `open`, `step`, `state` and `capture` reach it. `skel::conformance::Puppet` is a minimal `Game` (with `Config = ()`, which already implements `JsonSchema`) holding one fixture skeleton, inside `skel` itself, so the crate's own tests (21, 23) need no game crate.
29. **Assets.** `assets.json` gains `"skeletons": { "<name>": { "path": "art/hero.skel.json" | "spine": "art/hero.json" | "dragonbones": "art/hero_ske.json", "images": "art/hero/", "scale": "0.05", "ignore": [] } }`. `cargo xtask assets <game>` imports any Spine or DragonBones file to `.skel.json` (written as `skeletons/<name>.skel.json` beside the generated `sprites.rs`), packs each image the skeleton names from `images` (`<attachment path>.png`) into the game's atlas, validates with `from_json` against the packed names, and writes `skeletons.rs` with one `pub static <NAME>: LazyLock<SkeletonId>` per skeleton (it parses the embedded `.skel.json` with `include_str!`, binds it to the atlas and leaks it to `&'static`), `register()`, and constants for its bones, slots, animations, skins, IK and events (`hero::anim::WALK`). `cargo xtask assets --check` covers skeletons too. A skeleton whose image is missing is an error naming the attachment and the expected path.
30. **Goldens.** `skel::conformance` holds fixture skeletons as `.skel.json` data (a chain, a weighted mesh, an IK arm, a layered character) and, for each, the expected pose hash (bone affines, geometry points, fired events) at fixed ticks under fixed calls, committed as data. They run in the gate on Linux and in every local test run on macOS, so a difference between the two shows up as a failing test on one of them; the browser build is checked by hand once in SK-17 (the gate runs no wasm tests).

### Importers

31. **Independent readers, and which formats.** `devtools::skel_import` reads Spine JSON (the export format of Spine 4.1 to 4.3, accepting both the older `transform` and the 4.2 `inherit` bone key) and DragonBones JSON (format 5.5). Each is an independent implementation written from the public format documentation and from exports made for this project's tests; no Spine or DragonBones runtime code is copied, ported, linked or bound, and implementers are told not to consult the runtime sources (decision 4). Each reader supports exactly the features of this contract; any other feature that changes the pose (transform, path or physics constraints, clipping, linked meshes, sequences, non-normal blend modes, dark colours, IK stretch, compress or softness, the `noScaleOrReflection` inherit mode) is an error naming the feature and the item, unless `assets.json` lists it under `"ignore"` for that skeleton, which drops it with a warning in the tool's output. Fields that do not change the pose (editor colours, audio paths, `nonessential` data) are skipped silently. The axis conversion for each format (Spine is y-up like the world; DragonBones is y-down) is stated in `docs/skeleton-format.md`'s importing section and checked against the test exports. The `.skel.json`'s `source` records the reader and the source format's version.
32. **Importer safety.** Import runs at build time on the developer's files, but the readers still treat input as untrusted: a 64 MiB file limit, rule 5's counts, JSON nesting at most 64, no panics on any input (proptest over truncated and mutated fixture exports in SK-14b and SK-18), and errors with the JSON path of the offending item.

### Performance

33. **Budgets.** On the reference machine (the Hetzner gate box, as the netcode contract uses), with the `skel_demo` character (about 40 bones, 2 tracks, 4 weighted meshes of about 200 vertices): `pose()` plus `geometry()` under 20 microseconds single-threaded, and `Skeleton::update` under 2 microseconds; a `Skeleton` value under 512 bytes plus 64 bytes per track entry. `linterna skel-bench` measures these with the same fixtures and prints them; SK-17 records the first figures in the LOG. These are targets the bench reports, not gate checks (decision 8).

## Error behavior

- `SkeletonData::from_json` returns `SkelError::Format { path, reason }` for JSON that does not match the format and `SkelError::Invalid { item, reason }` for rule 5 failures; `bind` returns `SkelError::Sprite { attachment, name }` for an unknown sprite. Neither panics.
- `Skeleton::set`, `queue`, `set_skins`, `set_attachment` and `set_ik_target` with a track index above 15 or an id whose fingerprint tag is not this skeleton's are `debug_assert` failures and do nothing in release (the ids come from generated constants, so a mismatch is a programming error); `TrackPlay` with a negative speed or a weight outside 0..=1 is clamped.
- `Skeleton`'s `Deserialize` returns a serde error naming the skeleton, skin, animation or slot it could not resolve, or the name that has several registered skeletons, none with the saved fingerprint.
- The importers return `ImportError { file, json_path, reason }`, listing every unsupported feature found, not only the first.
- `DrawItem::Mesh` that is malformed draws nothing (rule 20); the debug overlay counts such items.

## Conformance tests

All run headless in the gate unless marked. Test files are new files in each crate's `tests/`. Each test names the rules it checks. "Fixtures" are `skel::conformance::{chain, weighted, ik_arm, layered}`.

### `fixed` (SK-1)

1. `affine_composes_like_scale_shear_rotate_translate` (rule 6): `from_parts` against hand-worked matrices; `then` is associative on exact cases; `inverse` round-trips within one unit in the last place; for unsheared matrices, including reflections (`from_parts` with a negative x or y scale), `from_parts(t, rotation(), scale(), [0, 0])` rebuilds the original matrix within two units per entry per whole unit of scale (the existing `sin` and `cos` err by a few raw units, which the scale multiplies); `to_degrees_fx` round-trips `from_degrees_fx` within one unit for (-180, 180]; products that overflow saturate (rule 7).
2. `atan2_is_exact_within_its_bound` (seam): every multiple of 1 degree around the circle and 10000 seeded points, against a table of exact angles committed as data (computed offline with exact arithmetic), within 2^12 units of a turn; axes and (0, 0) exactly.
3. `decimals_are_exact` (rule 3): `decimal_scaled`, `decimal_product_scaled` and `from_decimal` on decimals, exponents, ties to even, the extremes of `Fx` and of i64, and refusals (`1e10` for Fx, `abc`, `1.2.3`, empty); the saturating operators at their bounds.

### Data and format (SK-2, SK-3)

4. `setup_pose_world_transforms` (rule 6): the chain fixture's world transforms for each inherit mode, under a parent that is rotated, non-uniformly scaled, sheared and reflected, equal values hand-computed from rule 6's formulas.
5. `skel_json_round_trips_canonically` (rules 2, 4): each fixture's `to_json` reads back equal and writes byte-identical text, Bezier curves writing only their control points; the fingerprint changes when any value changes and not when only whitespace in the input changes, and `bind` changes it.
6. `validation_refuses_each_bad_input` (rule 5): one case per listed failure, each naming its item; a proptest of random edits of a fixture's JSON never panics; `bind` with an unknown name is `Sprite`.

### Timelines and state (SK-4 to SK-7)

7. `curves_interpolate_as_specified` (rule 8): linear, stepped and Bezier at key times, between keys, before the first and after the last; a Bezier with control points on the straight line equals linear within one unit; an overshooting Bezier and one between equal values; control points out of time order stay monotonic.
8. `timeline_values_follow_rule_10`: rotation 0 to 350 turns the long way; scale multiplies; colour multiplies setup and rounds; deform offsets apply per vertex; split channels with keys at different times.
9. `playhead_never_drifts` (rule 12): at 60 and 50 ticks per second and speeds 1, 0.5 and 1.3, the playhead after 10 million ticks equals the closed form; looping wraps exactly.
10. `update_once_equals_update_every_tick` (rules 13, 16): for a skeleton created mid-game (at tick 5000, `set` before its first `update` fires nothing from before 5000) and for scripted `set`, `queue` (behind looping, non-looping and speed-0 entries, behind a non-looping entry that ended long before the call, with delay 0 on an empty track, and on an empty track with a delay) and `clear` calls, updating every tick and updating only at the calls and at the end give equal `AnimState` and the same `FiredEvent` list.
11. `crossfade_and_layers_blend` (rules 13, 14): a mix's values at its start, middle and end equal rule 14's formula and never pass through setup for a channel both entries key; a channel only one entry keys fades between `base` and that entry's result with no jump at either end; Replace to Add and Add to Replace mixes have no jump at `r = 0` or `r = 1`; a `clear` fades to `base`; a `set` during a mix drops the oldest; Add tracks for each channel kind, scale using the key multiplier; an upper-body track leaves unkeyed bones alone; attachment swaps happen once at `r = 1/2`; rotation mixes take the short way.
12. `events_fire_once_in_order` (rule 16): keys at 0, mid and at the duration fire once per pass, including a key at 0 and `skel.complete` of a zero-length entry started by `set` (emitted on the next `update`, with their own tick), both the 0 and the duration key at a wrap in the order key at `D`, `skel.loop`, key at 0, a 1000-tick jump fires every passed key and one `skel.loop` per loop, two tracks sort by rule 16's key, a mixing-out entry fires only while its share is more than one half (`r < 1/2`); `skel.complete` once.
13. `ik_reaches_or_points` (rule 17): one- and two-bone, reachable and out of reach, both bend directions, under `flip_x` (the bend mirrors) and under a reflected ancestor bone, mix 0, one half and 1, target at the parent; for reachable targets the tip lands within 1/256 of the chain's total length of the target.

### Skinning, geometry and queries (SK-8)

14. `skinning_matches_hand_computed_vertices` (rule 18): the weighted fixture's vertices at three ticks equal hand-computed values; plain and weighted meshes with deforms; regions as quads; flips applied to bones, points and geometry alike, including bones under `OnlyTranslation` and `NoRotation` (a hat on a `NoRotation` bone mirrors with the body).
15. `bounds_and_points_match_geometry` (rule 19): a bounding box drawn and queried at the same tick agrees; `contains` on edges and corners and with overlapping boxes (topmost wins).
16. `pose_is_a_pure_function_of_the_skeleton` (rules 11, 15): `pose()` twice and on a clone gives identical poses; a proptest of random `set`, `queue`, `clear`, skin and IK target calls never panics and `Pose::saturations` stays 0 for the fixtures' ranges, while a fixture scaled past `Fx`'s range reports saturations.

### Drawing (SK-9 to SK-11)

17. `mesh_items_validate_and_layer` (rule 20): malformed meshes draw nothing without panicking; meshes sort with sprites by layer then list order; existing goldens unchanged (rule 23, by the existing golden tests passing).
18. `textured_mesh_renders_its_sprite` (rule 20): a capture of a two-triangle mesh whose corners lie on whole pixels equals a capture of the same frame drawn as `Sprite` at the same pixel-aligned place within one channel value per pixel, for a frame on the atlas's second page as well as its first (lavapipe in the gate).
19. `mesh_vertices_interpolate_only_when_matching` (rule 21): through `render::interpolated_mesh_points`, at `t` one half a matching mesh's points sit halfway; a mesh whose point count or frame changed gives its current points; a `snap` mesh does not move.
20. `skeleton_draws_one_item_per_visible_slot` (rules 18, 21): ids are `base + slot`, hidden and clear slots draw nothing, draw-order keys reorder items, a golden capture of the `layered` fixture.

### Integration (SK-12, SK-13, SK-16)

21. `skeleton_serializes_for_agents_and_saves` (rule 26): `state_json` of `skel::conformance::Puppet` holds `bones`; a replay query on `/hero/bones/foot_l/y` finds the first tick the foot reaches the ground; the JSON deserializes back (after `register`) to an equal `Skeleton`; an unknown name (one nothing in the test binary registers), a name registered twice with different data, and unknown skin, animation and slot names are refused, while a changed fingerprint with one registered skeleton of that name loads; a save taken mid-mix with owed events loads to an equal `Skeleton`; the same fixture registered bound and unbound gives two entries; a save of `Puppet` written by `SaveFile::of` loads through `SaveFile::into_session` in a state where only `SaveGame::prepare` has registered the skeleton.
22. `skeleton_hash_covers_its_state` (rule 27): changing any field changes the hash; the same state built twice hashes equal.
23. `puppet_passes_the_sync_test` (rule 24): `netplay::sync_test` on `Puppet` at depths 1, 2 and 8 over a scripted run (`netplay` is a dev-dependency of `skel`).
24. `pose_goldens` (rule 30): every fixture's pose hashes at the committed ticks.
25. `bone_follow_places_a_node` (rule 25): a scene node follows a hand bone through a turn and a non-uniform scale, dropping shear as documented.
26. `agent_reaches_the_demo` (rule 28): through `agent::Engine` with the app registry, `open skel_demo`, `step 120`, `state /hero/bones` and `capture` succeed.

### Importers (SK-14, SK-15)

27. `imports_match_their_skel_json` (rules 3, 31): weights whose rounded values do not sum to one get the residue on the largest; fixture exports made for this project (a chain, a weighted mesh, IK, events, skins, draw order and curves) import to committed `.skel.json` files byte for byte, for Spine (SK-14) and DragonBones (SK-18) separately, and each imported fixture's pose goldens are committed beside it.
28. `importers_refuse_unsupported_features` (rule 31): one export per unsupported feature is an error naming it, every one is listed in one error, and `"ignore"` drops it with a warning.
29. `importers_survive_garbage` (rule 32): proptest truncations and mutations of every fixture export never panic and stay under the size limits.
30. `assets_build_skeletons` (rule 29): the `devtools` assets entry point that `cargo xtask assets` calls, run on a scratch game, writes `skeletons.rs` and the `.skel.json`, packs the images, and `--check` reports a changed export.

### Performance (SK-17, not in the gate)

31. `linterna skel-bench` prints rule 33's figures and the saturation count; the LOG records them.

## Steps and landing order

The plan (`docs/superpowers/plans/2026-12-17-skeletal-animation.md`) splits this into gate-sized steps SK-1 to SK-18 with parallel lanes. The fixed-point additions land first; the `FLOAT_FREE_CRATES` change lands as its own step right after the crate exists (PROCESS 6.1h: approvals and rule changes merge before their users); the renderer lane runs in parallel with the animation core.

## Decisions (2026-12-17, my calls)

1. **Fixed-point evaluation in the tick, interpolation only in drawing.** The task asked for exactly this split. The alternative, evaluating poses in `f32` for drawing and keeping only coarse state in the sim, would make hit boxes and attachment points differ from what is drawn and would break cross-platform replays the moment a game reads a bone. Integer evaluation costs a little speed (rule 33 measures it) and buys exact replays, rollback and agent queries of bone positions.
2. **Our own runtime, no new crate.** No Rust crate evaluates skeletons in fixed point, and the existing Spine runtimes carry per-user license terms (decision 4). The core is a few thousand lines in small steps.
3. **Pose derived, not stored.** Storing the pose in state would multiply a character's state by about 30 and its clone cost for rollback, and would let a pose drift from the tracks that made it. Computing it from a small `AnimState` is what makes `update` once equal `update` every tick (rule 13) and keeps saves tiny. A game that reads bones several times per tick calls `pose()` once.
4. **Spine JSON first, DragonBones second, through independent readers into our own format.** Spine is what most 2D animators use, and its JSON export format is publicly documented (esotericsoftware.com/spine-json-format). Esoteric's licenses govern their runtimes and their editor: the Spine Runtimes License (esotericsoftware.com/spine-runtimes-license) requires every user of a product that integrates their runtimes to hold a Spine Editor license. Esoteric's owner has said in public forum answers (esotericsoftware.com/forum/d/10079-licence-questions, 2018, and esotericsoftware.com/forum/d/17841, 2022) that users own their exported data and that a runtime written from scratch without their code is not encumbered by the runtimes license and may carry its own license. These are informal statements, not a contract; the owner decided on 2026-12-17 that no written confirmation from Esoteric is needed, because the importer is an independent reader of Spine's exported JSON and never copies or ports Spine or DragonBones runtime code. So we read Spine JSON with our own reader, written from the public format page and our own test exports, and never copy, port, link or bind their runtime code; implementers are told not to consult it (we cannot attest what any person or model has seen in the past, only what the code is derived from). Animators who author in the Spine Editor need their own editor license, as they would for any engine. Free tools are reported to write Spine JSON (an open-source browser editor, Bone 2D, announced in late 2026); SK-14a checks one before relying on it, and owner decision 2 covers fixture exports. DragonBones publishes its JSON format specification in an MIT-licensed repository and its runtimes are MIT, which makes it the legally simplest format; its editor is effectively frozen, so it comes second, for existing art and for exports from COA Tools. Spriter and Creature are dormant, Rive is a vector and state-machine format for UI, and glTF skins have no slots, draw order or attachment swaps, so none of those is read. Both importers convert at build time into `.skel.json`, which we own and document: the runtime never parses a third-party format, a game's shipped data is in our format, and agents can write skeletons directly.
5. **Microsecond integer time.** Seconds as `Fx` cannot represent 1/60 exactly and would drift; ticks would bind data to one tick rate. Microseconds from the authored seconds, with the playhead computed from the tick count in closed form, are exact for any tick rate.
6. **Affine world transforms in `skel`, not `scene`.** Spine-style skeletons need shear and non-uniform scale under rotation; `scene`'s decomposed transform cannot express them and changing it would change every scene user's results. `scene` follows bones through a documented decomposition (rule 25).
7. **A clear subset, refused loudly.** Transform, path and physics constraints, clipping, linked meshes, sequences and blend modes are each a sizeable feature; a character that uses one would look wrong if silently dropped. They are refused with names, droppable on purpose with `"ignore"`, and queued as later steps if a game needs them.
8. **Budgets as bench targets, not gate checks.** The gate's performance checks cover the horde simulator; a per-subsystem performance gate is its own project. The bench prints the figures, and a regression is caught by the owner's review of the LOG figures.
9. **No editor.** Owner policy is on-demand, agent-built tools rather than an editor; the format is designed so an agent can write and edit skeletons, and a skeleton viewer is a candidate on-demand tool after SK-18.
10. **Vertex interpolation, not pose re-evaluation, between ticks.** Re-evaluating the pose at fractional time would need the renderer to know skeletons and `Game::draw` to take a fraction; pairing mesh items by id and moving each vertex uses the mechanism every other item already uses. At 60 ticks per second the difference is invisible; at low tick rates a fast swing is drawn along chords, which the guide mentions.

## Owner decisions (2026-12-17)

1. **No written confirmation from Esoteric.** The importer is an independent reader of Spine's exported JSON, written from the public format page; no Spine or DragonBones runtime code is copied, ported, linked or bound (decision 4, rule 31). No email from Esoteric is needed.
2. **Fixture exports.** Test fixtures are made with free tools that write the same formats (Bone 2D for Spine JSON once SK-14a has checked its output, a DragonBones 5.5 install or COA Tools for DragonBones) where they run headlessly; otherwise they are small hand-written files following the published format documentation, each clearly labeled as hand-written in the file and the LOG. No paid Spine license is bought.
3. **Default feature.** `skel` is default-on in the facade (rule 28) so the gate tests it; a game that wants the smallest build turns it off, which also turns off `scene`'s optional `skel` feature (bone following, SK-16), so `skel` is not compiled.

## Review notes

Review rounds are recorded at the end of the plan.
